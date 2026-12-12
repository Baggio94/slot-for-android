//! APPS, slot.'s own page (3.5.0, Siham 2026-12-11): Android's apps in a
//! grid of tiles drawn as Shelves draws its own, in place of the Android
//! page it had been (slow to open, its cursor lost on the way down).
//!
//! Kotlin (AppsCatalog) hands over the list and each app's icon; the page
//! asks it to open an app, mark one as a game, or choose the Home app.
use super::*;
use super::shelves_grid::{fit, panel};
use std::collections::HashMap;
use std::sync::LazyLock;

/// An app on the page: its name, its package, and whether it's on the
/// Android shelf (the green badge; Y here).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AppEntry {
    pub(crate) label: String,
    pub(crate) package: String,
    pub(crate) game: bool,
}

/// An app's icon as Kotlin drew it: straight-alpha RGBA rows. `stamp`: the
/// app's last update, to draw it again only when the app changed.
pub(crate) struct AppIcon {
    pub(crate) stamp: i64,
    pub(crate) rgba: Vec<u8>,
    pub(crate) w: u32,
    pub(crate) h: u32,
    pub(crate) serial: u64,
}

/// The list Kotlin sent last, not yet taken by the page.
pub(crate) static APPS_LIST: Mutex<Option<Vec<AppEntry>>> = Mutex::new(None);
/// Every icon Kotlin sent, by package: kept for the process, so the page
/// opens with them.
pub(crate) static APP_ICONS: LazyLock<Mutex<HashMap<String, AppIcon>>> = LazyLock::new(Default::default);
pub(crate) static APP_ICON_SERIAL: AtomicU64 = AtomicU64::new(0);
/// What the page asks of Kotlin ("refresh", "open:<package>",
/// "game:<package>", "home"), with UI action 104.
pub(crate) static APPS_COMMANDS: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

/// The list from Kotlin's JSON: [{"l": name, "p": package, "g": game}].
pub(crate) fn parse_apps(json: &str) -> Option<Vec<AppEntry>> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    Some(value.as_array()?.iter().filter_map(|app| Some(AppEntry {
        label: app.get("l")?.as_str()?.to_owned(),
        package: app.get("p")?.as_str()?.to_owned(),
        game: app.get("g").and_then(|g| g.as_bool()).unwrap_or(false),
    })).collect())
}

/// Android's premultiplied RGBA (Bitmap.copyPixelsToBuffer) to straight
/// alpha, as the compositor blends; none when the size doesn't add up.
pub(crate) fn straight_icon(mut rgba: Vec<u8>, w: i32, h: i32) -> Option<(Vec<u8>, u32, u32)> {
    let (w, h) = (u32::try_from(w).ok()?, u32::try_from(h).ok()?);
    if w == 0 || h == 0 || w > 512 || h > 512 || rgba.len() != (w * h * 4) as usize { return None; }
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a == 0 { px[0] = 0; px[1] = 0; px[2] = 0; continue; }
        if a < 255 {
            for c in &mut px[..3] { *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8; }
        }
    }
    Some((rgba, w, h))
}

/// The grid, in the 480-high frame: its sides, top, tiles and gaps.
const SIDE: f32 = 28.0;
const TOP: f32 = 87.0;
const GAP: f32 = 10.0;
const TILE_H: f32 = 144.0;
const ROWS: usize = 2;
const ICON: f32 = 72.0;
const ICON_TOP: f32 = 15.0;
/// The name's room under the icon, from the tile's top.
const NAME_TOP: f32 = 96.0;
const NAME_SCALE: f32 = 0.36;
/// Set as Home, right of the title.
const HOME_W: f32 = 135.0;
const HOME_H: f32 = 28.0;
const HOME_Y: f32 = 40.0;
/// Icons put on the GPU in one frame at most: opening never waits on them.
const UPLOADS_A_FRAME: usize = 6;

/// Five columns on a 3:2 screen, as many for its width elsewhere.
pub(super) fn apps_columns() -> usize {
    (5.0 * out_w() as f32 / OUT_H as f32 / 1.5).round().clamp(3.0, 7.0) as usize
}

fn tile_w(cols: usize) -> f32 {
    (out_w() as f32 - 2.0 * SIDE - GAP * (cols - 1) as f32) / cols as f32
}

fn home_rect() -> [f32; 4] {
    [out_w() as f32 - 32.0 - HOME_W, HOME_Y, HOME_W, HOME_H]
}

#[derive(Default)]
pub(super) struct AppsPage {
    pub(super) entries: Vec<AppEntry>,
    pub(super) cursor: usize,
    /// Set as Home has the cursor (up from the first row).
    pub(super) home: bool,
    /// The first row shown, and the rows' place sliding to it.
    pub(super) first_row: usize,
    pub(super) scroll: f32,
    ticked: Option<Instant>,
    /// Icons on the GPU, by package, with the serial they were put there at.
    icons: HashMap<String, (slot_gfx::TexId, u64)>,
    badge: Option<slot_gfx::TexId>,
    /// A game marked or unmarked: the Android shelf follows on the way out.
    marked: bool,
    /// Where a finger came down.
    press: Option<(f32, f32)>,
}

impl Engine {
    /// Menu > Apps.
    pub(super) fn open_apps(&mut self) {
        self.take_apps_list();
        self.apps.home = false;
        self.apps.ticked = None;
        self.apps.scroll = self.apps.first_row as f32;
        self.overlay = ShelfOverlay::Apps;
        self.menu_opened = Instant::now();
        self.apps_command("refresh".into());
    }

    fn apps_command(&mut self, command: String) {
        APPS_COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).push_back(command);
        UI_ACTION.lock().unwrap_or_else(|e| e.into_inner()).push_back(104);
    }

    /// Kotlin's newest list, the cursor kept on the app it was on.
    fn take_apps_list(&mut self) {
        let Some(list) = APPS_LIST.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
        let page = &mut self.apps;
        let was = page.entries.get(page.cursor).map(|e| e.package.clone());
        page.entries = list;
        page.cursor = was.and_then(|p| page.entries.iter().position(|e| e.package == p))
            .unwrap_or(page.cursor).min(page.entries.len().saturating_sub(1));
        self.keep_app_visible();
    }

    fn keep_app_visible(&mut self) {
        let cols = apps_columns();
        let page = &mut self.apps;
        let row = page.cursor / cols;
        let rows = page.entries.len().div_ceil(cols);
        if row < page.first_row { page.first_row = row; }
        if row >= page.first_row + ROWS { page.first_row = row + 1 - ROWS; }
        page.first_row = page.first_row.min(rows.saturating_sub(ROWS));
    }

    fn leave_apps(&mut self) {
        if std::mem::take(&mut self.apps.marked) {
            // The Android shelf as the marks now have it.
            UI_ACTION.lock().unwrap_or_else(|e| e.into_inner()).push_back(100);
        }
        self.apps.press = None;
        self.overlay = ShelfOverlay::Menu { row: 3 };
    }

    pub(super) fn apps_key(&mut self, code: i32) {
        let cols = apps_columns();
        let n = self.apps.entries.len();
        let page = &mut self.apps;
        match code {
            97 | 108 => { self.leave_apps(); return; }
            96 => { self.open_chosen_app(); return; }
            100 if !page.home => {
                let Some(entry) = page.entries.get_mut(page.cursor) else { return };
                entry.game = !entry.game;
                let command = format!("game:{}", entry.package);
                page.marked = true;
                self.apps_command(command);
                return;
            }
            19 if !page.home => {
                if page.cursor < cols { page.home = true; } else { page.cursor -= cols; }
            }
            20 if page.home => page.home = n == 0,
            20 => {
                if page.cursor + cols < n { page.cursor += cols; }
                // From the row above the last, short of it: its last app.
                else if page.cursor / cols + 1 < n.div_ceil(cols) { page.cursor = n - 1; }
            }
            21 if !page.home => page.cursor = page.cursor.saturating_sub(1),
            22 if !page.home => if page.cursor + 1 < n { page.cursor += 1; },
            // L1 and R1: a screen of apps up or down.
            102 if !page.home => page.cursor = page.cursor.saturating_sub(cols * ROWS),
            103 if !page.home => page.cursor = (page.cursor + cols * ROWS).min(n.saturating_sub(1)),
            _ => return,
        }
        self.keep_app_visible();
    }

    /// A: the app under the cursor, or Android's choice of Home app. slot.
    /// waits for it as for any page of Android's (ExternalReturn).
    fn open_chosen_app(&mut self) {
        if self.external_pending { return; }
        let command = if self.apps.home { "home".to_owned() } else {
            let Some(entry) = self.apps.entries.get(self.apps.cursor) else { return };
            format!("open:{}", entry.package)
        };
        self.external_pending = true;
        self.apps_command(command);
    }

    /// A finger on the page: a tap opens the app under it, or Set as Home.
    pub(super) fn apps_touch(&mut self, action: u8, x: f32, y: f32) {
        match action {
            super::touch::DOWN => self.apps.press = Some((x, y)),
            super::touch::UP => {
                let Some((x0, y0)) = self.apps.press.take() else { return };
                if (x - x0).abs() > 14.0 || (y - y0).abs() > 14.0 { return; }
                let [hx, hy, hw, hh] = home_rect();
                if x >= hx && x <= hx + hw && y >= hy - 6.0 && y <= hy + hh + 6.0 {
                    self.apps.home = true;
                    self.open_chosen_app();
                    return;
                }
                if let Some(i) = (0..self.apps.entries.len()).find(|&i| {
                    let [cx, cy, cw, ch] = self.app_cell(i);
                    x >= cx && x <= cx + cw && y >= cy && y <= cy + ch && cy >= TOP - 1.0
                        && cy + ch <= TOP + ROWS as f32 * (TILE_H + GAP)
                }) {
                    self.apps.home = false;
                    self.apps.cursor = i;
                    self.open_chosen_app();
                }
            }
            _ => {}
        }
    }

    fn app_cell(&self, i: usize) -> [f32; 4] {
        let cols = apps_columns();
        let w = tile_w(cols);
        let (row, col) = (i / cols, i % cols);
        [SIDE + col as f32 * (w + GAP), TOP + (row as f32 - self.apps.scroll) * (TILE_H + GAP), w, TILE_H]
    }

    /// Before drawing: the newest list, the rows' slide, the icons in view
    /// on the GPU, and the faces of the names and buttons.
    pub(super) fn prepare_apps(&mut self) {
        if !matches!(self.overlay, ShelfOverlay::Apps) { return; }
        self.take_apps_list();
        self.tile_corners();
        let now = Instant::now();
        let dt = self.apps.ticked.replace(now).map_or(0.0, |t| (now - t).as_secs_f32().min(0.1));
        let goal = self.apps.first_row as f32;
        let page = &mut self.apps;
        page.scroll += (goal - page.scroll) * (1.0 - (-dt * 18.0).exp());
        if (goal - page.scroll).abs() < 0.002 { page.scroll = goal; }
        if page.badge.is_none() {
            let (rgba, side) = game_badge();
            page.badge = Some(self.gpu.create_texture(side, side, &rgba));
        }
        // The rows in view and the next: their icons, then their names.
        let cols = apps_columns();
        let first = (self.apps.scroll.floor().max(0.0) as usize) * cols;
        let shown = first..(first + cols * (ROWS + 1)).min(self.apps.entries.len());
        let mut uploads = 0;
        {
            let icons = APP_ICONS.lock().unwrap_or_else(|e| e.into_inner());
            for i in shown.clone() {
                if uploads >= UPLOADS_A_FRAME { break; }
                let package = &self.apps.entries[i].package;
                let Some(icon) = icons.get(package) else { continue };
                match self.apps.icons.get(package).copied() {
                    Some((_, serial)) if serial == icon.serial => {}
                    Some((tex, _)) => {
                        self.gpu.update_texture(tex, icon.w, icon.h, &icon.rgba);
                        self.apps.icons.insert(package.clone(), (tex, icon.serial));
                        uploads += 1;
                    }
                    None => {
                        let tex = self.gpu.create_texture(icon.w, icon.h, &icon.rgba);
                        self.apps.icons.insert(package.clone(), (tex, icon.serial));
                        uploads += 1;
                    }
                }
            }
        }
        let room = tile_w(cols) - 16.0;
        let names: Vec<String> = shown.flat_map(|i| {
            super::romm::caption_lines(&self.apps.entries[i].label.to_uppercase(), room, NAME_SCALE, 2, false).0
        }).collect();
        for line in names { self.controls_face(&line, true); }
        self.controls_face("APPS", true);
        self.controls_face("SET AS HOME", true);
        for (key, label) in [("A", "OPEN"), ("Y", "GAME"), ("B", "BACK")] { self.controls_hint(key, label); }
    }

    pub(super) fn draw_apps(&self, out: &mut Vec<Draw>) {
        self.draw_menu_ground(0.0, out);
        let width = out_w() as f32;
        let fade = slot_ui::ease((self.menu_opened.elapsed().as_secs_f32() / 0.16).clamp(0.0, 1.0));
        let face = |text: &str| self.controls_faces.get(&Self::face_key(text, true)).copied();
        self.draw_menu_header("Menu", face("APPS"), fade, out);
        let Some(corners) = self.shelves_grid_corners() else { return };
        let ground = menu_ground();
        let light = 0.299 * ground[0] + 0.587 * ground[1] + 0.114 * ground[2] > 0.5;
        let ink = self.menu_ink();
        let ink_rgb = ink.map_or([1.0, 1.0, 1.0], |m| m.ink);
        let paper = [ground[0], ground[1], ground[2]];
        let page = &self.apps;
        // Set as Home: a pill, filled in the page's ink when chosen.
        let [hx, hy, hw, hh] = home_rect();
        if page.home {
            panel(out, corners, [hx, hy, hw, hh], hh / 2.0, [ink_rgb[0], ink_rgb[1], ink_rgb[2], fade], ink);
            out.push(Draw::Ink(Some(slot_gfx::InkMap { paper, ink: paper })));
        } else {
            let fill = if light { 0.38 } else { 0.065 };
            panel(out, corners, [hx, hy, hw, hh], hh / 2.0, [1.0, 1.0, 1.0, fill * fade], ink);
            out.push(Draw::Ink(ink));
        }
        if let Some(home) = face("SET AS HOME") {
            fit(home, hx + hw / 2.0, hy + hh / 2.0, hw - 22.0, hh * 0.62,
                if page.home { fade } else { 0.7 * fade }, out);
        }
        out.push(Draw::Ink(ink));
        // The tiles: the rows in view, one sliding in or out fading at the edge.
        let bottom = TOP + ROWS as f32 * (TILE_H + GAP) - GAP;
        for (i, entry) in page.entries.iter().enumerate() {
            let [x, y, w, h] = self.app_cell(i);
            let outside = (TOP - y).max(0.0) + (y + h - bottom).max(0.0);
            if outside >= h * 0.4 { continue; }
            let alpha = fade * (1.0 - outside / (h * 0.4)).clamp(0.0, 1.0);
            let chosen = !page.home && i == page.cursor;
            self.draw_tile(out, [x, y, w, h], chosen, light, ground, alpha, ink);
            // The icon in its own colours, a little larger when chosen.
            let side = if chosen { ICON * 1.04 } else { ICON };
            let (ix, iy) = (x + (w - side) / 2.0, y + ICON_TOP - (side - ICON) / 2.0);
            out.push(Draw::Ink(None));
            match page.icons.get(&entry.package) {
                Some(&(tex, _)) => out.push(Draw::Tex { x: ix, y: iy, w: side, h: side, tex, alpha }),
                None => panel(out, corners, [ix, iy, side, side], side * 0.22, [1.0, 1.0, 1.0, 0.08 * alpha], None),
            }
            if entry.game {
                if let Some(tex) = page.badge {
                    // In the tile's corner, clear of the icon (Siham 2026-12-11).
                    let b = 18.0;
                    out.push(Draw::Tex { x: x + w - b - 4.5, y: y + 4.5, w: b, h: b, tex, alpha });
                }
            }
            out.push(Draw::Ink(ink));
            // The name: two lines at most, in a pill when chosen.
            let (lines, scale) = super::romm::caption_lines(&entry.label.to_uppercase(), w - 16.0, NAME_SCALE, 2, false);
            let faces: Vec<_> = lines.iter().filter_map(|l| face(l)).collect();
            let Some(&(_, _, fh)) = faces.first() else { continue };
            let line_h = super::romm::caption_line_h(fh, scale);
            let block = line_h * (faces.len() - 1) as f32 + fh as f32 * scale * 0.76;
            let name_y = y + NAME_TOP + (h - 8.0 - NAME_TOP - block) / 2.0 - fh as f32 * scale * 0.12;
            if chosen {
                let text_w = faces.iter().map(|f| (f.1 as f32 * scale).min(w - 16.0)).fold(0.0, f32::max);
                // The face's own margin plus a little: the pill hugs the name (Siham 2026-12-11).
                let (pw, ph) = (text_w + 8.0, block + 8.0);
                let pill = [x + (w - pw) / 2.0, name_y + fh as f32 * scale * 0.12 - 4.0, pw, ph];
                panel(out, corners, pill, (ph / 2.0).min(12.0), [ink_rgb[0], ink_rgb[1], ink_rgb[2], alpha], ink);
                out.push(Draw::Ink(Some(slot_gfx::InkMap { paper, ink: paper })));
                self.draw_caption(out, &lines, x + w / 2.0, w - 16.0, name_y, scale, alpha, (usize::MAX - 5, i));
            } else {
                self.draw_caption(out, &lines, x + w / 2.0, w - 16.0, name_y, scale, 0.86 * alpha, (usize::MAX - 5, i));
            }
            out.push(Draw::Ink(ink));
        }
        // Where the page is, right of the tiles.
        let cols = apps_columns();
        let rows = page.entries.len().div_ceil(cols);
        if rows > ROWS {
            let tone = if light { 0.0 } else { 1.0 };
            let (bx, top, view) = (width - 12.0, TOP, bottom - TOP);
            out.push(Draw::Rect { x: bx, y: top, w: 3.0, h: view, colour: [tone, tone, tone, 0.12 * fade] });
            out.push(Draw::Rect { x: bx, y: top + view * page.scroll / rows as f32, w: 3.0,
                h: view * ROWS as f32 / rows as f32, colour: [tone, tone, tone, 0.6 * fade] });
        }
        // The legend.
        let start = out.len();
        out.push(Draw::Ink(ink));
        let hints: Vec<(slot_gfx::TexId, u32)> = [("A", "OPEN"), ("Y", "GAME"), ("B", "BACK")].iter()
            .filter(|(key, _)| !(page.home && *key == "Y"))
            .filter_map(|key| self.controls_hint_faces.get(key).copied()).collect();
        let fade_legend = fade * self.menu_feedback_alpha();
        for (tex, w, x) in centred_hints(&hints, LEGEND_GAP) {
            out.push(Draw::Tex { x, y: self.legend_y(), w: w as f32, h: HINT_H as f32, tex, alpha: fade_legend });
        }
        self.theme_hints(start, out);
        out.push(Draw::Ink(None));
    }
}

/// The game badge: a green disc and a white pad (as Android's APPS page
/// had it, slot_game_badge.xml), drawn at 4× and averaged down.
fn game_badge() -> (Vec<u8>, u32) {
    const SIDE: u32 = 56;
    const SS: u32 = 4;
    let unit = SIDE as f32 / 24.0;
    let inside_round = |px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32| {
        let cx = px.clamp(x + r, x + w - r);
        let cy = py.clamp(y + r, y + h - r);
        (px - cx).powi(2) + (py - cy).powi(2) <= r * r && px >= x && px <= x + w && py >= y && py <= y + h
    };
    let mut rgba = vec![0u8; (SIDE * SIDE * 4) as usize];
    for py in 0..SIDE {
        for px in 0..SIDE {
            let (mut cover, mut sum) = (0.0f32, [0.0f32; 3]);
            for sy in 0..SS {
                for sx in 0..SS {
                    // In the badge's own 24-unit frame.
                    let x = (px as f32 + (sx as f32 + 0.5) / SS as f32) / unit;
                    let y = (py as f32 + (sy as f32 + 0.5) / SS as f32) / unit;
                    if (x - 12.0).powi(2) + (y - 12.0).powi(2) > 11.5 * 11.5 { continue; }
                    let mut c = [0x3d as f32, 0xdc as f32, 0x84 as f32];
                    if inside_round(x, y, 4.0, 7.6, 16.0, 9.2, 4.2) {
                        c = [255.0; 3];
                        let cross = (x >= 7.3 && x <= 8.7 && y >= 10.2 && y <= 14.2)
                            || (x >= 6.0 && x <= 10.0 && y >= 11.5 && y <= 12.9);
                        let dots = (x - 15.4).powi(2) + (y - 11.1).powi(2) <= 1.0
                            || (x - 17.2).powi(2) + (y - 13.3).powi(2) <= 1.0;
                        if cross || dots { c = [0x1f as f32, 0x6b as f32, 0x43 as f32]; }
                    }
                    cover += 1.0;
                    for k in 0..3 { sum[k] += c[k]; }
                }
            }
            if cover == 0.0 { continue; }
            let o = ((py * SIDE + px) * 4) as usize;
            for k in 0..3 { rgba[o + k] = (sum[k] / cover).round() as u8; }
            rgba[o + 3] = (cover / (SS * SS) as f32 * 255.0).round() as u8;
        }
    }
    (rgba, SIDE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_reads_kotlins_json() {
        let list = parse_apps(r#"[{"l":"Sonic Mania","p":"com.sonic","g":true},{"l":"Files","p":"com.files"},{"p":"no.name"}]"#).unwrap();
        assert_eq!(list, vec![
            AppEntry { label: "Sonic Mania".into(), package: "com.sonic".into(), game: true },
            AppEntry { label: "Files".into(), package: "com.files".into(), game: false },
        ]);
        assert!(parse_apps("not json").is_none());
    }

    #[test]
    fn icons_lose_androids_premultiplied_alpha() {
        let (rgba, w, h) = straight_icon(vec![100, 50, 0, 128, 9, 9, 9, 0, 10, 20, 30, 255, 0, 0, 0, 0], 2, 2).unwrap();
        assert_eq!((w, h), (2, 2));
        assert_eq!(&rgba[..4], &[199, 100, 0, 128]);
        assert_eq!(&rgba[4..8], &[0, 0, 0, 0]);
        assert_eq!(&rgba[8..12], &[10, 20, 30, 255]);
        assert!(straight_icon(vec![0; 12], 2, 2).is_none());
    }

    #[test]
    fn the_badge_is_a_green_disc_with_a_white_pad() {
        let (rgba, side) = game_badge();
        let at = |x: u32, y: u32| { let o = ((y * side + x) * 4) as usize; [rgba[o], rgba[o + 1], rgba[o + 2], rgba[o + 3]] };
        assert_eq!(at(0, 0)[3], 0, "outside the disc");
        assert_eq!(at(side / 2, side / 10), [0x3d, 0xdc, 0x84, 255], "the disc");
        assert_eq!(at(side * 12 / 24, side * 15 / 24)[..3], [255, 255, 255], "the pad");
    }
}
