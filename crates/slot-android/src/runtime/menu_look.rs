//! The menus' shared look: the rounded bar under the selected row, a long
//! page's sliding rows and its scroll bar, the path line over the title, and
//! the cart beside the main and game menus.
use super::*;
use crate::controls::VISIBLE_ROWS;

/// The paths over the menus' pages, drawn ahead (prepare_menu_look).
const MENU_PATHS_AHEAD: [&str; 9] = ["slot.", "Menu", "Menu \u{203a} Library", "Menu \u{203a} Settings",
    "Settings \u{203a} Interface", "Settings \u{203a} Systems", "Settings \u{203a} Controls",
    "Menu \u{203a} Cart Studio", "Game Menu"];

/// An unselected row's ink, against the selected row's.
pub(super) const ROW_REST: f32 = 0.58;
/// A page's title: where it sits under its path line.
pub(super) const TITLE_Y: f32 = 38.0;
const PATH_Y: f32 = 20.0;
/// The path line's ink starts where the title's does.
const PATH_X: f32 = 44.0;
/// The side cart needs this much room beside the rows.
const SIDE_MIN: f32 = 236.0;
const SIDE_MAX: f32 = 340.0;

/// Where a row sits below the first row's place while its page is `scroll`
/// down a list that can go `max`, and how much of it shows: a row sliding
/// out of the six fades away, and the row at an edge dims while more rows
/// wait beyond it. None once it is out of sight.
pub(super) fn row_place(index: usize, count: usize, scroll: f32, max: f32, visible: usize)
    -> Option<(f32, f32)> {
    let dy = index as f32 * QUICK_PITCH - scroll;
    let last = (count.min(visible).max(1) - 1) as f32 * QUICK_PITCH;
    let outside = (-dy).max(dy - last).max(0.0);
    if outside >= QUICK_PITCH { return None; }
    let mut shows = (1.0 - outside / QUICK_PITCH).powi(2);
    if max > 0.0 {
        let half = QUICK_PITCH / 2.0;
        let at_top = (1.0 - dy.abs() / half).clamp(0.0, 1.0);
        let at_bottom = (1.0 - (dy - last).abs() / half).clamp(0.0, 1.0);
        shows *= 1.0 - 0.5 * at_top * (scroll / half).clamp(0.0, 1.0);
        shows *= 1.0 - 0.5 * at_bottom * ((max - scroll) / half).clamp(0.0, 1.0);
    }
    Some((dy, shows))
}

/// Rows made ready each side of the ones on screen.
const NEAR_ROWS: usize = 8;
/// The scroll bar's thumb is never shorter: on a game's 200 cheats it was a
/// dot nobody saw (Siham 2026-12-28).
const THUMB_MIN: f32 = 28.0;

/// Where the thumb goes on a bar of `h` and how tall it is, `scroll` px down
/// a list of `count` rows showing `visible` of them.
fn scrollbar_thumb(scroll: f32, visible: usize, count: usize, h: f32) -> (f32, f32) {
    let tall = (visible as f32 / count as f32 * h).max(THUMB_MIN).min(h);
    let travel = (count - visible) as f32 * QUICK_PITCH;
    ((scroll / travel).clamp(0.0, 1.0) * (h - tall), tall)
}

/// Whether a row is on screen or about to be: near the first row shown (the
/// list `scroll` down) or near the selected one, where the list slides to.
/// Only these get their text: a game can have thousands of cheats.
pub(super) fn row_near(index: usize, scroll: f32, selected: usize) -> bool {
    let first = (scroll.max(0.0) / QUICK_PITCH) as usize;
    (first.saturating_sub(NEAR_ROWS)..=first + VISIBLE_ROWS + NEAR_ROWS).contains(&index)
        || index.abs_diff(selected) <= NEAR_ROWS
}

/// What a legend says, to write it again in another ink.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum HintSpec {
    Key(String, String),
    Arrows(String),
    /// A controller button alone: no word, nothing to rewrite.
    Art(String),
}

impl HintSpec {
    fn face(&self, ink: Option<[u8; 3]>, swap: bool) -> slot_ui::UndoFace {
        let cap = |key: &str| -> String { crate::controls::menu_keycap(key, swap).to_owned() };
        match (self, ink) {
            (Self::Key(key, label), Some(ink)) => slot_ui::hint_face_ink(&cap(key), label, ink),
            (Self::Key(key, label), None) => slot_ui::hint_face(&cap(key), label),
            (Self::Arrows(label), Some(ink)) => slot_ui::arrows_hint_face_ink(label, ink),
            (Self::Arrows(label), None) => slot_ui::arrows_hint_face(label),
            (Self::Art(key), _) => slot_ui::key_art(&cap(key)).unwrap_or_else(|| slot_ui::hint_face(&cap(key), "")),
        }
    }
}

pub(super) struct InkHint {
    white: slot_gfx::TexId,
    themed: slot_gfx::TexId,
    spec: HintSpec,
}

impl Engine {
    /// How far the shown page's list is scrolled, and how far it can go.
    pub(super) fn menu_scroll(&self, count: usize) -> (f32, f32) {
        let max = count.saturating_sub(self.visible_rows()) as f32 * QUICK_PITCH;
        (self.menu_scroll_y.clamp(0.0, max), max)
    }

    /// Rows a page shows at once: six, three on the in-game Screen page, so
    /// the game stays in view as it is tuned (Siham 2026-11-15).
    pub(super) fn visible_rows(&self) -> usize {
        if self.screen_panel() { 3 } else { VISIBLE_ROWS }
    }

    pub(super) fn menu_row_place(&self, index: usize, count: usize) -> Option<(f32, f32)> {
        let (scroll, max) = self.menu_scroll(count);
        row_place(index, count, scroll, max, self.visible_rows())
    }

    /// The selected row's bar from `x0` to `x1`, its top at `y`.
    pub(super) fn draw_menu_pill(&self, x0: f32, x1: f32, y: f32, alpha: f32, out: &mut Vec<Draw>) {
        let [(left, lw, h), (middle, _, _), (right, rw, _)] = self.menu_pill;
        self.pill_band.set(Some([x0, x1, y, h as f32]));
        let (x0, x1) = (x0.round(), x1.round());
        let (lw, rw, h) = (lw as f32, rw as f32, h as f32);
        if x1 - x0 < lw + rw { return; }
        // The ends land on whole panel pixels (slot_gfx::on_grid): the
        // middle spans exactly between them, or at a density such as the RG
        // Rotate's 1.5 a hairline opens or doubles at a join.
        let grid = panel_size().0 as f32 / out_w() as f32;
        let middle_x0 = ((x0 * grid).round() + slot_ui::density::px(lw as u32) as f32) / grid;
        let middle_x1 = ((x1 - rw) * grid).round() / grid;
        let rows = panel_size().1 as f32 / OUT_H as f32;
        let middle_y = (y * rows).round() / rows;
        // The bar is already in the palette's colour.
        self.without_ink(out, |out| {
            out.push(Draw::Tex { x: x0, y, w: lw, h, tex: left, alpha });
            out.push(Draw::Tex { x: middle_x0, y: middle_y, w: middle_x1 - middle_x0, h, tex: middle, alpha });
            out.push(Draw::Tex { x: x1 - rw, y, w: rw, h, tex: right, alpha });
        });
    }

    /// The Light or Original page's ink (menu_style::ink_map), on the pages
    /// that take it: not the in-game Screen page over the game, nor the core
    /// picker, Save States or Multiplayer, which keep their own art.
    pub(super) fn menu_ink(&self) -> Option<slot_gfx::InkMap> {
        if self.screen_panel() || matches!(self.overlay, ShelfOverlay::None | ShelfOverlay::Core
            | ShelfOverlay::States | ShelfOverlay::Multiplayer) { return None; }
        menu_style::ink_map()
    }

    /// Art among a page's text (carts, covers, the bar): drawn as it is.
    pub(super) fn without_ink(&self, out: &mut Vec<Draw>, draw: impl FnOnce(&mut Vec<Draw>)) {
        let ink = self.menu_ink();
        if ink.is_some() { out.push(Draw::Ink(None)); }
        draw(out);
        if ink.is_some() { out.push(Draw::Ink(ink)); }
    }

    /// A cart drawn over a menu page: its own colours, or grey while its
    /// card is out (beta39), then the page's ink again.
    pub(super) fn with_cart_ink(&self, out: &mut Vec<Draw>, draw: impl FnOnce(&mut Vec<Draw>)) {
        let (menu, cart) = (self.menu_ink(), self.cart_ink());
        let switch = menu.is_some() || cart.is_some();
        if switch { out.push(Draw::Ink(cart)); }
        draw(out);
        if switch { out.push(Draw::Ink(menu)); }
    }

    /// The theme's page colours (its file's pages): the same everywhere,
    /// the console's of the cart on the slot, or none for the pages' own
    /// art; the bar redrawn when they change.
    pub(super) fn update_menu_palette(&mut self) {
        let theme = self.settings.appearance.def();
        let want = match theme.pages {
            slot_ui::themes::Pages::Console(_) => self.shelves.get(self.active)
                .and_then(|s| s.carts.get(s.index))
                .and_then(|cart| theme.palette(slot_ui::bitmaps::console_slot_family(cart))),
            _ => theme.palette(0),
        };
        if theme.black != menu_style::oled() { menu_style::set_oled(theme.black); }
        if want != menu_style::palette() {
            menu_style::set_palette(want);
            self.refresh_menu_pill();
        }
        self.refresh_ink_hints();
    }

    /// Light and Original: each legend drawn on a page keeps its keycap as
    /// in Dark and writes its word in the page's ink, rather than the whole
    /// face going through Draw::Ink, which muddied the keys (Siham
    /// 2026-11-14). Swaps the legends among `out[start..]` for their twins.
    pub(super) fn theme_hints(&self, start: usize, out: &mut Vec<Draw>) {
        if self.hint_ink.is_none() { return; }
        let tail = out.split_off(start);
        let mut ink = self.menu_ink();
        for draw in tail {
            match draw {
                Draw::Ink(now) => { ink = now; out.push(draw); }
                Draw::Tex { x, y, w, h, tex, alpha } if ink.is_some() => {
                    match self.ink_hints.iter().find(|hint| hint.white == tex) {
                        Some(hint) => {
                            out.push(Draw::Ink(None));
                            out.push(Draw::Tex { x, y, w, h, tex: hint.themed, alpha });
                            out.push(Draw::Ink(ink));
                        }
                        None => out.push(draw),
                    }
                }
                _ => out.push(draw),
            }
        }
    }

    /// A legend's twin in the current ink (see theme_hints).
    pub(super) fn register_ink_hint(&mut self, white: slot_gfx::TexId, spec: HintSpec) {
        if self.ink_hints.iter().any(|hint| hint.white == white) { return; }
        let swap = self.controls.menu_swap_ab;
        if swap { self.gpu.update_face(white, &spec.face(None, true)); }
        let themed = self.gpu.create_face(&spec.face(self.hint_ink, swap));
        self.ink_hints.push(InkHint { white, themed, spec });
    }

    /// The legends made with the engine; Controls, Cart Studio, the
    /// library and RomM add theirs as they make them (controls_hint).
    fn register_engine_hints(&mut self) {
        use HintSpec::{Arrows, Key};
        let key = |k: &str, l: &str| Key(k.into(), l.into());
        let mut hints = vec![
            (self.menu_hints[0].0, key("A", "Select")), (self.menu_hints[1].0, key("B", "Back")),
            (self.game_menu_hints[0].0, key("B", "Back")), (self.game_menu_hints[1].0, key("SEL+R1", "Save")),
            (self.game_menu_hints[2].0, key("SEL+L1", "Load")),
            (self.settings_hints[0].0, key("B", "Back")), (self.settings_hints[1].0, Arrows("Change".into())),
        ];
        hints.push((self.screen_size_hint.0, key("L1+R1", "Size")));
        hints.push((self.about_logs_hint.0, key("X", "Logs")));
        for (white, spec) in hints { self.register_ink_hint(white, spec); }
    }

    /// The legends' twins rewritten when the ink changes.
    fn refresh_ink_hints(&mut self) {
        if self.ink_hints.is_empty() { self.register_engine_hints(); }
        let ink = menu_style::palette().and_then(|p| p.ink);
        let swap = self.controls.menu_swap_ab;
        if ink == self.hint_ink && swap == self.hint_swap_ab { return; }
        let changed = swap != self.hint_swap_ab;
        self.hint_ink = ink;
        self.hint_swap_ab = swap;
        for i in 0..self.ink_hints.len() {
            let hint = &self.ink_hints[i];
            if changed { self.gpu.update_face(hint.white, &hint.spec.face(None, swap)); }
            self.gpu.update_face(hint.themed, &hint.spec.face(ink, swap));
        }
        if changed { self.refresh_fixed_ab_hints(); }
    }

    fn refresh_fixed_ab_hints(&mut self) {
        let swap = self.controls.menu_swap_ab;
        let cap = |key: &'static str| crate::controls::menu_keycap(key, swap);
        let plain = [
            (self.screen_key_hints[0].0, "B", ""),
            (self.core_legend_faces[0].0, "B", "Cancel"),
            (self.core_legend_faces[2].0, "A", "Choose"),
        ];
        for (tex, key, label) in plain {
            self.gpu.update_face(tex, &slot_ui::hint_face(cap(key), label));
        }
        let dark = menu_style::DARK_INK;
        for (tex, key, label) in [(self.core_legend_dark[0].0, "B", "Cancel"),
            (self.core_legend_dark[2].0, "A", "Choose"), (self.screen_dark_hints[0].0, "B", "Back")] {
            self.gpu.update_face(tex, &slot_ui::hint_face_ink(cap(key), label, dark));
        }
        for (i, ink) in [[246,244,239], [23,23,25]].into_iter().enumerate() {
            for (tex, key, label) in [
                (self.link_switch_hints[i][0].0, "B", "Cancel"),
                (self.link_switch_hints[i][3].0, "A", "Link"),
                (self.link_connected_hints[i][0].0, "B", "Back"),
                (self.link_connected_hints[i][1].0, "A", "End Link"),
                (self.link_failed_hints[i][0].0, "A", "OK"),
                (self.link_inet_hints[i][5].0, "A", "Join"),
            ] { self.gpu.update_face(tex, &slot_ui::hint_face_ink(cap(key), label, ink)); }
        }
    }

    pub(super) fn refresh_menu_pill(&mut self) {
        for (face, (tex, _, _)) in menu_style::pill_faces().iter().zip(self.menu_pill) {
            self.gpu.update_face(tex, face);
        }
    }

    /// The selected row's bar on a page of `count` rows whose first row is
    /// at `top`: it follows the cursor, and slides with a long page's list.
    pub(super) fn draw_menu_cursor(&self, top: f32, selected: usize, count: usize, x1: f32,
                                   alpha: f32, out: &mut Vec<Draw>) {
        let (scroll, _) = self.menu_scroll(count);
        let shown = count.min(self.visible_rows()).max(1) as f32;
        let cursor = if self.menu_cursor_y.is_finite() { self.menu_cursor_y }
            else { top + selected as f32 * QUICK_PITCH };
        let y = (cursor - scroll).clamp(top - QUICK_PITCH, top + shown * QUICK_PITCH);
        self.draw_menu_pill(PILL_LEFT, x1, y + (QUICK_PITCH - PILL_H as f32) / 2.0, alpha, out);
    }

    /// Hide what a long page's sliding rows leave above and below its six.
    pub(super) fn draw_menu_bands(&self, top: f32, count: usize, out: &mut Vec<Draw>) {
        if count <= VISIBLE_ROWS { return; }
        let width = out_w() as f32;
        let bottom = top + VISIBLE_ROWS as f32 * QUICK_PITCH - 2.0;
        out.push(Draw::Rect { x: 0.0, y: 0.0, w: width, h: top + 2.0, colour: menu_ground() });
        out.push(Draw::Rect { x: 0.0, y: bottom, w: width, h: OUT_H as f32 - bottom, colour: menu_ground() });
    }

    /// A long page's scroll bar, right of its rows.
    pub(super) fn draw_menu_scrollbar(&self, top: f32, count: usize, fade: f32, out: &mut Vec<Draw>) {
        let visible = self.visible_rows();
        if count <= visible { return; }
        let (scroll, _) = self.menu_scroll(count);
        let x = out_w() as f32 - 12.0;
        let (y, h) = (top + 8.0, visible as f32 * QUICK_PITCH - 16.0);
        let (at, tall) = scrollbar_thumb(scroll, visible, count, h);
        out.push(Draw::Rect { x, y, w: 3.0, h, colour: [1.0, 1.0, 1.0, 0.07 * fade] });
        out.push(Draw::Rect {
            x, y: (y + at).round(), w: 3.0, h: tall.round(),
            colour: [0.56, 0.56, 0.60, fade],
        });
    }

    /// A page's path line, then its title under it.
    pub(super) fn draw_menu_header(&self, path: &'static str,
                                   title: Option<(slot_gfx::TexId, u32, u32)>,
                                   fade: f32, out: &mut Vec<Draw>) {
        let width = out_w() as f32;
        if let Some(&(tex, w, h)) = self.menu_paths.get(path) {
            let scale = 1.0f32.min((width - 2.0 * PATH_X) / w.max(1) as f32);
            out.push(Draw::Tex { x: PATH_X, y: PATH_Y, w: w as f32 * scale, h: h as f32 * scale,
                tex, alpha: 0.5 * fade });
        }
        if let Some((tex, w, h)) = title.filter(|t| t.1 > 0) {
            let scale = 0.79f32.min((width - 70.0) / w as f32);
            out.push(Draw::Tex { x: 32.0, y: TITLE_Y, w: w as f32 * scale, h: h as f32 * scale,
                tex, alpha: fade });
        }
    }

    /// The path line over a menu page's title: where the page is.
    pub(super) fn menu_path(&self, heading: usize) -> &'static str {
        let game = self.game.is_some();
        match heading {
            0 => "slot.",
            5 => "Menu",
            151 => "Menu \u{203a} Library",
            19 => "Paused",
            26 if game => "Game Menu",
            26 => "Menu",
            33 | 50 if game => "Game Menu \u{203a} Settings",
            59 | 148 => "Settings \u{203a} Interface",
            33 | 50 | 82 | 117 | 147 => "Menu \u{203a} Settings",
            h if super::SYSTEM_TITLES.contains(&h) => "Settings \u{203a} Systems",
            _ => "",
        }
    }

    /// The path line over a Controls or Cheats page.
    pub(super) fn controls_path(&self) -> &'static str {
        let game = self.game.is_some();
        match self.overlay {
            ShelfOverlay::ControlsSettings { .. } => "Menu \u{203a} Settings",
            ShelfOverlay::ControlsPort { .. } | ShelfOverlay::Hotkeys { .. } => "Settings \u{203a} Controls",
            ShelfOverlay::LayoutPorts { .. } | ShelfOverlay::LayoutPort { .. } if game => "Game Menu \u{203a} Settings",
            ShelfOverlay::LayoutPorts { .. } | ShelfOverlay::LayoutPort { .. } => "Settings \u{203a} Systems",
            ShelfOverlay::Cheats { .. } => "Game Menu",
            ShelfOverlay::PauseMachineSettings { .. } => "Game Menu \u{203a} Settings",
            ShelfOverlay::Organizer { .. } => self.org_path(),
            _ => "",
        }
    }

    /// Whether a menu row opens a page of its own.
    pub(super) fn menu_row_opens(&self, heading: usize, item: usize) -> bool {
        match heading {
            // The main menu, Settings (the game's too, but its Reset to
            // global) and the Systems list.
            0 | 117 => true,
            26 => item != 57,
            // The game menu's Save States, Multiplayer, Cheats and Settings.
            19 => matches!(item, 22 | 25 | 66 | 134),
            // Library's slot. Folder, Saves & States and RomM Server.
            5 => matches!(item, 135 | 149 | 150),
            // Interface's Wallpaper and Status Bar.
            82 => matches!(item, 83 | 58),
            // A system's Controls, the Nintendo 64's HD Textures.
            h if super::SYSTEM_TITLES.contains(&h) => matches!(item, 125 | super::textures_page::HD_TEXTURES),
            _ => false,
        }
    }

    /// The path line and side-cart faces the shown page needs.
    pub(super) fn prepare_menu_look(&mut self) {
        let path = match self.overlay {
            ShelfOverlay::None | ShelfOverlay::Core | ShelfOverlay::States | ShelfOverlay::Shelves { .. }
            | ShelfOverlay::Multiplayer | ShelfOverlay::About { .. } => "",
            ShelfOverlay::CartStudio | ShelfOverlay::CartLibrary | ShelfOverlay::Romm
            | ShelfOverlay::Apps => self.studio_page_path(),
            ShelfOverlay::InterfaceSettings { .. } => self.menu_path(59),
            ShelfOverlay::RotateSettings { .. } => self.menu_path(147),
            ShelfOverlay::WallpaperSettings { .. } => self.menu_path(148),
            ShelfOverlay::ControlsSettings { .. } | ShelfOverlay::ControlsPort { .. }
            | ShelfOverlay::LayoutPorts { .. } | ShelfOverlay::LayoutPort { .. }
            | ShelfOverlay::Hotkeys { .. } | ShelfOverlay::Cheats { .. }
            | ShelfOverlay::PauseMachineSettings { .. }
            | ShelfOverlay::Organizer { .. } => self.controls_path(),
            ShelfOverlay::Menu { .. } => self.menu_path(0),
            ShelfOverlay::Library { .. } => self.menu_path(5),
            ShelfOverlay::SavesStates { .. } => self.menu_path(151),
            ShelfOverlay::GameMenu { .. } => self.menu_path(19),
            ShelfOverlay::Settings { .. } | ShelfOverlay::PauseSettings { .. } => self.menu_path(26),
            ShelfOverlay::ScreenSystemSettings { .. } => self.menu_path(91),
            _ => self.menu_path(33),
        };
        // The menus' paths drawn ahead on a still shelf, one a frame
        // (beta42): a page's first opening drew its own, ~50 ms on the KONKR.
        if matches!(self.overlay, ShelfOverlay::None) && self.game.is_none() && !self.inserted
            && self.last_cart_navigation.elapsed() >= Duration::from_secs(2)
            && !self.shelves.get(self.active).is_some_and(|s| s.is_scrolling()) {
            if let Some(&ahead) = MENU_PATHS_AHEAD.iter().find(|p| !self.menu_paths.contains_key(*p)) {
                let face = menu_style::menu_path_face(ahead);
                let tex = self.gpu.create_face(&face);
                self.menu_paths.insert(ahead, (tex, face.w, face.h));
            }
        }
        if !path.is_empty() && !self.menu_paths.contains_key(path) {
            let face = menu_style::menu_path_face(path);
            let tex = self.gpu.create_face(&face);
            self.menu_paths.insert(path, (tex, face.w, face.h));
        }
        if !matches!(self.overlay, ShelfOverlay::GameMenu { .. }) { return; }
        let Some(cart) = self.shelves.get(self.active).and_then(|s| s.carts.get(s.index)) else {
            return;
        };
        let name = slot_ui::label_text(cart);
        let key = format!("{name}\n{}", cart.platform.name());
        if self.menu_side.as_ref().is_some_and(|(seen, _)| *seen == key) { return; }
        let title = slot_ui::quick_value_face(&name, true);
        let system = menu_style::menu_path_face(cart.platform.name());
        if title.w == 0 || system.w == 0 { return; }
        let faces = match self.menu_side.take() {
            Some((_, [a, b])) => {
                self.gpu.update_face(a.0, &title);
                self.gpu.update_face(b.0, &system);
                [(a.0, title.w, title.h), (b.0, system.w, system.h)]
            }
            None => [(self.gpu.create_face(&title), title.w, title.h),
                     (self.gpu.create_face(&system), system.w, system.h)],
        };
        self.menu_side = Some((key, faces));
    }

    /// The room right of the main or game menu's rows for the selected
    /// cart, where the screen is wide enough for both.
    pub(super) fn menu_side_room(&self, heading: usize, items: &[usize]) -> Option<f32> {
        if heading != 19 || self.menu_side.is_none() { return None; }
        let shelf = self.shelves.get(self.active)?;
        shelf.carts.get(shelf.index)?;
        shelf.face(shelf.index)?;
        let widest = items.iter()
            .filter_map(|&item| self.menu_textures.get(item)).map(|t| t.1).max().unwrap_or(0);
        let room = out_w() as f32 - (37.0 + widest as f32 * 0.79 + 40.0);
        (room >= SIDE_MIN).then_some(room.min(SIDE_MAX))
    }

    /// The selected cart, its title and its system, centred in `room` at
    /// the right of `shown` rows from `top`.
    pub(super) fn draw_menu_side(&self, room: f32, top: f32, shown: usize, fade: f32,
                                 out: &mut Vec<Draw>) {
        let Some((_, [title, system])) = self.menu_side else { return };
        let Some(shelf) = self.shelves.get(self.active) else { return };
        let (Some(cart), Some(tex)) = (shelf.carts.get(shelf.index), shelf.face(shelf.index)) else {
            return;
        };
        let (bw, bh) = slot_ui::body_box(slot_ui::body_of(cart));
        let (bw, bh) = (bw.max(1) as f32, bh.max(1) as f32);
        let k = ((room - 64.0).min(264.0) / bw).min(170.0 / bh);
        let (w, h) = ((bw * k).round(), (bh * k).round());
        let centre = (out_w() as f32 - room / 2.0).round();
        let lines = room - 28.0;
        let title_scale = 0.56f32.min(lines / title.1.max(1) as f32);
        let system_scale = 1.0f32.min(lines / system.1.max(1) as f32);
        let (title_h, system_h) = (title.2 as f32 * title_scale, system.2 as f32 * system_scale);
        let block = h + 10.0 + title_h + system_h;
        let y = (top + shown as f32 * QUICK_PITCH / 2.0 - block / 2.0).round();
        self.without_ink(out, |out| {
            if let Some(shadow) = self.cached_cart_shadow(cart) {
                out.push(shadow.draw(centre - w / 2.0, y, w, h, fade));
            }
            out.push(Draw::Tex { x: centre - w / 2.0, y, w, h, tex, alpha: fade });
        });
        let title_w = title.1 as f32 * title_scale;
        out.push(Draw::Tex { x: (centre - title_w / 2.0).round(), y: y + h + 10.0,
            w: title_w, h: title_h, tex: title.0, alpha: 0.92 * fade });
        let system_w = system.1 as f32 * system_scale;
        out.push(Draw::Tex { x: (centre - system_w / 2.0).round(), y: y + h + 10.0 + title_h,
            w: system_w, h: system_h, tex: system.0, alpha: 0.5 * fade });
    }

    pub(super) fn studio_page_path(&self) -> &'static str {
        match self.overlay {
            ShelfOverlay::CartLibrary | ShelfOverlay::Apps => "Menu",
            // From Menu > Cart Studio's shelves, or X on a cart of the home.
            ShelfOverlay::CartStudio if self.studio.as_ref().is_some_and(|s| s.from_library) =>
                "Menu \u{203a} Cart Studio",
            ShelfOverlay::CartStudio => "slot.",
            ShelfOverlay::Romm => "Menu \u{203a} Library",
            _ => "",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_with_thousands_of_cheats_shows_every_title_on_screen() {
        // Turok has 30,887: all their titles at once pushed the first ones
        // out of the 400 kept, and only OFF was left on screen.
        let count = 30_887;
        let max = (count - VISIBLE_ROWS) as f32 * QUICK_PITCH;
        for selected in [0, 5, 400, 1264, count - 1] {
            let top = selected.saturating_sub(VISIBLE_ROWS - 1);
            let scroll = top as f32 * QUICK_PITCH;
            for index in 0..count {
                let near = row_near(index, scroll, selected);
                assert!(near || row_place(index, count, scroll, max, VISIBLE_ROWS).is_none(), "row {index}");
            }
            assert!((0..count).filter(|&i| row_near(i, scroll, selected)).count() < 40);
        }
        // L2 / R2 page six rows down: they are ready before the list slides.
        assert!((6..12).all(|index| row_near(index, 0.0, 6)));
    }

    #[test]
    fn the_scroll_bar_can_be_seen_on_the_longest_list() {
        let h = 312.0;
        for count in [7, 12, 200, 30_887] {
            let max = (count - VISIBLE_ROWS) as f32 * QUICK_PITCH;
            let (top, tall) = scrollbar_thumb(0.0, VISIBLE_ROWS, count, h);
            assert_eq!(top, 0.0);
            assert!(tall >= THUMB_MIN, "{count} rows: {tall}");
            // At the end it touches the bottom of its bar, never past it.
            let (last, tall) = scrollbar_thumb(max, VISIBLE_ROWS, count, h);
            assert!((last + tall - h).abs() < 0.1, "{count} rows: {last} + {tall}");
        }
        // A page a little too long: its share of the bar, as before.
        assert_eq!(scrollbar_thumb(0.0, 6, 8, h).1, 234.0);
    }

    #[test]
    fn every_row_that_opens_a_page_has_its_arrow() {
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(0, None).unwrap();
        assert!(engine.menu_row_opens(5, LIBRARY_ROWS[LIBRARY_SLOT_ROW]), "Library's slot. Folder");
        assert!(engine.menu_row_opens(5, 150) && engine.menu_row_opens(5, 135));
        let arrows = |engine: &Engine| {
            let mut out = Vec::new();
            engine.draw_controls(&mut out);
            out.iter().filter(|d| matches!(d, Draw::Tex { tex, .. } if *tex == engine.menu_opens.0)).count()
        };
        engine.overlay = ShelfOverlay::ControlsSettings { row: 0 };
        engine.draw(0, || {});
        assert_eq!(arrows(&engine), 1, "Hotkeys");
        engine.overlay = ShelfOverlay::Hotkeys { row: 0 };
        engine.draw(0, || {});
        assert_eq!(arrows(&engine), 0);
    }

    #[test]
    fn a_short_page_keeps_every_row_whole() {
        for i in 0..5 {
            assert_eq!(row_place(i, 5, 0.0, 0.0, VISIBLE_ROWS), Some((i as f32 * QUICK_PITCH, 1.0)));
        }
    }

    #[test]
    fn a_long_page_dims_the_edge_row_before_hidden_rows() {
        let max = 2.0 * QUICK_PITCH;
        // At the top: nothing above, more below.
        assert_eq!(row_place(0, 8, 0.0, max, VISIBLE_ROWS).unwrap().1, 1.0);
        assert_eq!(row_place(5, 8, 0.0, max, VISIBLE_ROWS).unwrap().1, 0.5);
        assert!(row_place(6, 8, 0.0, max, VISIBLE_ROWS).is_none(), "the seventh row is out of sight");
        // At the end: more above, nothing below.
        assert_eq!(row_place(2, 8, max, max, VISIBLE_ROWS).unwrap(), (0.0, 0.5));
        assert_eq!(row_place(7, 8, max, max, VISIBLE_ROWS).unwrap().1, 1.0);
        assert!(row_place(1, 8, max, max, VISIBLE_ROWS).is_none());
    }

    #[test]
    fn a_row_fades_as_it_slides_out() {
        let max = 2.0 * QUICK_PITCH;
        let (dy, shows) = row_place(0, 8, QUICK_PITCH / 2.0, max, VISIBLE_ROWS).unwrap();
        assert_eq!(dy, -QUICK_PITCH / 2.0);
        assert!(shows > 0.0 && shows < 0.5);
        // The rows between the edges stay whole throughout.
        assert_eq!(row_place(3, 8, QUICK_PITCH / 2.0, max, VISIBLE_ROWS).unwrap().1, 1.0);
    }
}

/// Writes the menus as drawn, one PNG a page, into $SCRATCH_MENUS: a look
/// at them without a handheld. Does nothing without the variable.
#[cfg(all(test, target_os = "linux"))]
mod render {
    use super::*;

    #[test]
    fn apps_and_bios_picker_return_to_their_original_menu_row() {
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, Some(&entries())).unwrap();
        for page in [ShelfOverlay::Library { row: 2 },
                     ShelfOverlay::SavesStates { row: 1 }] {
            engine.overlay = page;
            engine.handle(Input::Key(96, true));
            assert!(engine.external_pending);
            engine.handle(Input::Suspend);
            engine.handle(Input::Reset);
            assert_eq!(engine.overlay, page);
            engine.handle(Input::ExternalReturn);
            assert!(!engine.external_pending);
            assert_eq!(engine.overlay, page);
            assert!(engine.menu_held.is_none());
        }
        // Refresh Library opens nothing: back to the shelf, where its scan shows.
        engine.overlay = ShelfOverlay::Library { row: 5 };
        engine.handle(Input::Key(96, true));
        assert_eq!(engine.overlay, ShelfOverlay::None);
        assert!(!engine.external_pending);
    }

    #[test]
    fn a_collections_page_opens_from_shelves_and_goes_back_there() {
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, Some(&entries())).unwrap();
        engine.organization.collections = vec![crate::organizer::Collection {
            id: "a".into(), name: "Platform".into(), ..Default::default() }];
        let shelves = ShelfOverlay::Shelves { rack: COLLECTION_BASE };
        engine.overlay = shelves;
        engine.organizer_tile(COLLECTION_BASE);
        assert_eq!(engine.overlay, ShelfOverlay::Organizer { row: 0 });
        assert_eq!((engine.org_heading().as_str(), engine.org_path()), ("PLATFORM", "Shelves"));
        let rows = |engine: &Engine| engine.org_rows().into_iter().map(|row| row.label).collect::<Vec<_>>();
        assert_eq!(rows(&engine), ["Games", "Rename", "Sort", "Hide", "Delete"]);
        // Delete asks first, Cancel on top; B is back on the page, then on Shelves.
        for _ in 0..4 { engine.handle(Input::Key(20, true)); engine.handle(Input::Key(20, false)); }
        engine.handle(Input::Key(96, true));
        assert_eq!(rows(&engine), ["Cancel", "Delete"]);
        engine.handle(Input::Key(97, true));
        assert_eq!(engine.overlay, ShelfOverlay::Organizer { row: 4 });
        engine.handle(Input::Key(97, true));
        assert_eq!(engine.overlay, shelves);
    }

    #[test]
    fn a_games_hd_textures_open_from_the_nintendo_64_page() {
        use super::super::textures_page::{TextureRow, HD_TEXTURES, TEXTURES_COMMANDS, TEXTURES_LIST};
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, Some(&entries())).unwrap();
        let game = |id: &str, title: &str, value: &str| TextureRow { id: id.into(), title: title.into(), value: value.into() };
        TEXTURES_COMMANDS.lock().unwrap().clear();
        *TEXTURES_LIST.lock().unwrap() = Some(vec![game("MARIOKART64", "Mario Kart 64", "596 MB"),
            game("SUPER MARIO 64", "Super Mario 64", "ON")]);
        let row = engine.page_rows(Platform::N64).iter().position(|&row| row == HD_TEXTURES).unwrap();
        let page = ShelfOverlay::ScreenSystemSettings { platform: Platform::N64, row };
        engine.overlay = page;
        engine.handle(Input::Key(96, true));
        assert_eq!(engine.overlay, ShelfOverlay::Organizer { row: 0 });
        assert_eq!(TEXTURES_COMMANDS.lock().unwrap().pop_front().as_deref(), Some("refresh"));
        assert_eq!((engine.org_heading().as_str(), engine.org_path()), ("HD TEXTURES", "Systems \u{203a} Nintendo 64"));
        let shown: Vec<_> = engine.org_rows().into_iter().map(|row| (row.label, row.value)).collect();
        assert_eq!(shown, [("Mario Kart 64".to_owned(), "596 MB".to_owned()), ("Super Mario 64".into(), "ON".into())]);
        engine.handle(Input::Key(20, true));
        engine.handle(Input::Key(96, true));
        assert_eq!(TEXTURES_COMMANDS.lock().unwrap().pop_front().as_deref(), Some("open:SUPER MARIO 64"));
        assert!(engine.external_pending, "the page waits behind the window");
        engine.handle(Input::ExternalReturn);
        assert_eq!(engine.overlay, ShelfOverlay::Organizer { row: 1 }, "back on its row");
        engine.handle(Input::Key(97, true));
        assert_eq!(engine.overlay, page);
    }

    #[test]
    fn apps_is_slots_own_page() {
        use super::super::apps_page::{AppEntry, APPS_COMMANDS, APPS_LIST};
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, Some(&entries())).unwrap();
        APPS_COMMANDS.lock().unwrap().clear();
        let app = |label: &str, package: &str, game: bool| AppEntry { label: label.into(), package: package.into(), game };
        *APPS_LIST.lock().unwrap() = Some((0..12).map(|i| app(&format!("App {i}"), &format!("p{i}"), i == 1)).collect());
        engine.overlay = ShelfOverlay::Menu { row: 3 };
        engine.handle(Input::Key(96, true));
        assert_eq!(engine.overlay, ShelfOverlay::Apps);
        assert!(!engine.external_pending);
        assert_eq!(APPS_COMMANDS.lock().unwrap().pop_front().as_deref(), Some("refresh"));
        assert_eq!(engine.apps.entries.len(), 12);
        // Down a row, right, then Y marks it a game.
        for key in [20, 22, 100] { engine.handle(Input::Key(key, true)); engine.handle(Input::Key(key, false)); }
        let cols = super::super::apps_page::apps_columns();
        assert_eq!(engine.apps.cursor, cols + 1);
        assert!(engine.apps.entries[cols + 1].game);
        assert_eq!(APPS_COMMANDS.lock().unwrap().pop_front(), Some(format!("game:p{}", cols + 1)));
        // Up past the first row: Set as Home; down again: the apps.
        for key in [19, 19] { engine.handle(Input::Key(key, true)); engine.handle(Input::Key(key, false)); }
        assert!(engine.apps.home);
        engine.handle(Input::Key(20, true));
        engine.handle(Input::Key(20, false));
        assert!(!engine.apps.home);
        // A opens the app; slot. waits on APPS for it.
        engine.handle(Input::Key(96, true));
        assert!(engine.external_pending);
        assert_eq!(APPS_COMMANDS.lock().unwrap().pop_front(), Some(format!("open:p{}", 1)));
        engine.handle(Input::Suspend);
        engine.handle(Input::Reset);
        engine.handle(Input::ExternalReturn);
        assert_eq!(engine.overlay, ShelfOverlay::Apps);
        assert_eq!(engine.apps.cursor, 1);
        // B: back to Menu, on Apps; the Android shelf follows the marks.
        engine.handle(Input::Key(97, true));
        assert_eq!(engine.overlay, ShelfOverlay::Menu { row: 3 });
        assert!(UI_ACTION.lock().unwrap().contains(&100));
        // The last row from the one above, short of it: its last app.
        engine.open_apps();
        engine.apps.cursor = cols * 2 - 1;
        engine.handle(Input::Key(20, true));
        assert_eq!(engine.apps.cursor, 11.min(cols * 3 - 1));
    }

    #[test]
    fn b_held_in_a_menu_goes_back_to_the_carousel() {
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, Some(&entries())).unwrap();
        // A press goes back one page, as ever.
        engine.overlay = ShelfOverlay::InterfaceSettings { row: 0 };
        engine.handle(Input::Key(97, true));
        let back = engine.overlay;
        assert!(!matches!(back, ShelfOverlay::None | ShelfOverlay::InterfaceSettings { .. }), "{back:?}");
        engine.handle(Input::Key(97, false));
        assert!(engine.menu_back_hold.is_none());
        engine.tick_menu_back_hold();
        assert_eq!(engine.overlay, back);
        // Held: all the way to the carousel, which the release leaves be.
        engine.overlay = ShelfOverlay::InterfaceSettings { row: 0 };
        engine.handle(Input::Key(97, true));
        engine.tick_menu_back_hold();
        assert_ne!(engine.overlay, ShelfOverlay::None, "not before its time");
        engine.menu_back_hold = Some(Instant::now() - crate::runtime::keys::MENU_BACK_HOLD);
        engine.tick_menu_back_hold();
        assert_eq!(engine.overlay, ShelfOverlay::None);
        engine.handle(Input::Key(97, false));
        assert_eq!(engine.overlay, ShelfOverlay::None);
        assert!(engine.shelves_back_hold.is_none(), "Shelves stay shut");
    }

    #[test]
    fn shelves_stays_open_through_a_sleep_and_comes_back_with_the_lid() {
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, Some(&entries())).unwrap();
        engine.open_shelves(false);
        let ShelfOverlay::Shelves { rack } = engine.overlay else { panic!("{:?}", engine.overlay) };
        engine.handle(Input::Suspend);
        engine.handle(Input::Reset);
        assert_eq!(engine.overlay, ShelfOverlay::Shelves { rack }, "kept through a sleep");
        // Other menus still close.
        engine.overlay = ShelfOverlay::Settings { row: 1 };
        engine.handle(Input::Reset);
        assert_eq!(engine.overlay, ShelfOverlay::None);
        // The Rotate's lid shuts Shelves for its cover, and opens it again.
        engine.overlay = ShelfOverlay::Shelves { rack };
        engine.on_lid_cover(true, true);
        assert_eq!(engine.overlay, ShelfOverlay::None);
        engine.reopen_lid_shelves();
        assert_eq!(engine.overlay, ShelfOverlay::None, "not while the lid is shut");
        engine.on_lid_cover(false, true);
        engine.reopen_lid_shelves();
        assert!(matches!(engine.overlay, ShelfOverlay::Shelves { .. }), "{:?}", engine.overlay);
        // A menu just shuts.
        engine.overlay = ShelfOverlay::Settings { row: 1 };
        engine.on_lid_cover(true, true);
        engine.on_lid_cover(false, true);
        engine.reopen_lid_shelves();
        assert_eq!(engine.overlay, ShelfOverlay::None);
    }

    #[test]
    fn cart_studio_names_the_page_it_was_opened_from() {
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, Some(&entries())).unwrap();
        engine.open_cart_studio();
        assert_eq!(engine.studio_page_path(), "slot.");
        let cart = engine.shelves[engine.active].carts[0].clone();
        engine.open_cart_studio_on(cart, None, true);
        assert_eq!(engine.studio_page_path(), "Menu \u{203a} Cart Studio");
    }

    /// Bright ink columns of the selected row, grouped into glyphs:
    /// (first column, last column, top row, bottom row).
    fn glyphs_in_row(engine: &mut Engine, row_y: (usize, usize)) -> Vec<(usize, usize, usize, usize)> {
        for _ in 0..40 {
            engine.draw(0, || {});
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        let rgba = engine.gpu.read_frame();
        let (w, _) = panel_size();
        let w = w as usize;
        let lit = |x: usize, y: usize| {
            let at = (y * w + x) * 4;
            (rgba[at] as u32 + rgba[at + 1] as u32 + rgba[at + 2] as u32) > 3 * 150
        };
        let mut glyphs: Vec<(usize, usize, usize, usize)> = Vec::new();
        for x in 0..w {
            let rows: Vec<usize> = (row_y.0..row_y.1).filter(|&y| lit(x, y)).collect();
            let (Some(&top), Some(&bottom)) = (rows.first(), rows.last()) else { continue };
            match glyphs.last_mut() {
                Some(g) if x <= g.1 + 6 => { g.1 = x; g.2 = g.2.min(top); g.3 = g.3.max(bottom); }
                _ => glyphs.push((x, x, top, bottom)),
            }
        }
        glyphs
    }

    #[test]
    fn setting_arrows_are_centred_on_their_value() {
        let _surface = slot_gfx::TestEgl::new();
        // Dark's bar and white text on this thread, whatever theme another
        // test left behind: a Light bar from the theme test running beside
        // it lit the whole row as one glyph (the CI's occasional failure).
        menu_style::set_palette(None);
        menu_style::set_oled(false);
        let mut engine = Engine::new(1, Some(&entries())).unwrap();
        engine.overlay = ShelfOverlay::GeneralSettings { row: 0 };
        let (_, h) = panel_size();
        let k = h as f32 / OUT_H as f32;
        // The selected row's band, in panel pixels.
        let top = engine.menu_rows_top(6);
        let band = ((top * k) as usize, ((top + QUICK_PITCH) * k) as usize);
        let glyphs = glyphs_in_row(&mut engine, band);
        let mid = |g: &(usize, usize, usize, usize)| (g.2 + g.3) as f32 / 2.0;
        // The arrows are the last glyph and the one before the value.
        let right_arrow = glyphs.last().unwrap();
        let value = &glyphs[glyphs.len() - 2];
        assert!((mid(right_arrow) - mid(value)).abs() <= 1.0,
            "arrow centred at {} but the value at {}", mid(right_arrow), mid(value));
    }

    #[test]
    fn light_and_original_menus_take_their_palette_and_dark_ink() {
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, Some(&entries())).unwrap();
        // Start from a known theme even if another fixture persisted settings.
        engine.settings.appearance = crate::settings::Appearance::DARK;
        menu_style::set_palette(None);
        menu_style::set_oled(false);
        engine.overlay = ShelfOverlay::Menu { row: 1 };
        let pixel = |engine: &mut Engine, x: f32, y: f32| {
            for _ in 0..30 {
                engine.draw(0, || {});
                std::thread::sleep(std::time::Duration::from_millis(12));
            }
            let rgba = engine.gpu.read_frame();
            let (w, h) = panel_size();
            let k = h as f32 / OUT_H as f32;
            let at = (((y * k) as usize) * w as usize + (x * k) as usize) * 4;
            [rgba[at], rgba[at + 1], rgba[at + 2]]
        };
        // Dark: no palette, no ink.
        assert_eq!(pixel(&mut engine, 700.0, 460.0), menu_style::menu_ground_rgb());
        assert!(engine.menu_ink().is_none());
        // Dark > OLED > Light.
        engine.cycle_appearance(true);
        engine.cycle_appearance(true);
        assert_eq!(pixel(&mut engine, 700.0, 460.0), slot_ui::themes::named("light").unwrap().palette(0).unwrap().ground);
        assert!(engine.menu_ink().is_some());
        // The selected row's bar is white and its label dark.
        let top = engine.menu_rows_top(6) + QUICK_PITCH;
        assert_eq!(pixel(&mut engine, 300.0, top + 8.0), [255, 255, 255]);
        let darkest = (40..240).map(|x| pixel(&mut engine, x as f32, top + QUICK_PITCH / 2.0))
            .map(|c| c.iter().map(|&v| v as u32).sum::<u32>()).min().unwrap();
        assert!(darkest < 3 * 90, "the selected label isn't dark: {darkest}");
        // Original on a GBA shelf: indigo, white text, nothing redrawn.
        engine.cycle_appearance(true);
        assert_eq!(pixel(&mut engine, 700.0, 460.0), slot_ui::themes::named("original").unwrap().palette(6).unwrap().ground);
        assert!(engine.menu_ink().is_none());
        // Back to Dark.
        engine.cycle_appearance(true);
        assert_eq!(pixel(&mut engine, 700.0, 460.0), menu_style::menu_ground_rgb());
        assert!(menu_style::palette().is_none());
    }

    #[test]
    fn light_legends_keep_their_keycaps_and_ink_only_their_words() {
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, Some(&entries())).unwrap();
        engine.overlay = ShelfOverlay::Menu { row: 1 };
        // Dark: the legends as made, nothing swapped.
        engine.draw(0, || {});
        let mut out = Vec::new();
        engine.draw_overlay(&mut out);
        let drawn = |out: &[Draw], tex| out.iter().position(|d| matches!(d, Draw::Tex { tex: t, .. } if *t == tex));
        assert!(drawn(&out, engine.menu_hints[0].0).is_some());
        // Light: each legend's twin, drawn with no ink map over it.
        engine.cycle_appearance(true);
        engine.cycle_appearance(true);
        engine.draw(0, || {});
        let mut out = Vec::new();
        engine.draw_overlay(&mut out);
        assert!(drawn(&out, engine.menu_hints[0].0).is_none());
        let twin = engine.ink_hints.iter().find(|h| h.white == engine.menu_hints[0].0).unwrap().themed;
        let at = drawn(&out, twin).expect("the Select legend's twin");
        assert_eq!(out[at - 1], Draw::Ink(None));
        assert_eq!(out[at + 1], Draw::Ink(engine.menu_ink()));
        // Its word is dark, its keycap the same as Dark's.
        let ink = menu_style::palette().unwrap().ink.unwrap();
        let light = slot_ui::hint_face_ink("A", "Select", ink);
        let dark = slot_ui::hint_face("A", "Select");
        let split = slot_ui::density::px(slot_ui::hint_label_x("A")) as usize;
        use slot_ui::density::Face;
        let (w, _) = light.texels();
        let rows = light.rgba.len() / 4 / w as usize;
        for y in 0..rows { for x in 0..w as usize {
            let at = (y * w as usize + x) * 4;
            if x < split { assert_eq!(light.rgba[at..at + 4], dark.rgba[at..at + 4], "keycap at {x},{y}"); }
        }}
        let word_dark = (0..rows).flat_map(|y| (split..w as usize).map(move |x| (y, x)))
            .any(|(y, x)| { let at = (y * w as usize + x) * 4; light.rgba[at + 3] > 200 && light.rgba[at] < 80 });
        assert!(word_dark, "the word isn't in the dark ink");
    }

    #[test]
    fn the_in_game_screen_page_s_words_can_be_read_on_every_bar() {
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, Some(&entries())).unwrap();
        let white = [engine.settings_hints[0], engine.screen_size_hint, engine.settings_hints[1]];
        // Dark, OLED: white words on the dark bar.
        assert_eq!(engine.screen_panel_words(), white);
        engine.cycle_appearance(true);
        assert_eq!(engine.screen_panel_words(), white);
        // Light: black words on the light bar (they were white: unreadable).
        engine.cycle_appearance(true);
        assert!(engine.settings.appearance.def().light);
        assert_eq!(engine.screen_panel_words(), engine.screen_dark_hints);
        // Original: white on the GBA's indigo.
        engine.cycle_appearance(true);
        assert_eq!(engine.screen_panel_words(), white);
    }

    #[test]
    fn the_default_wallpaper_is_the_shelf_s_mosaic_in_the_theme_s_colours() {
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, Some(&entries())).unwrap();
        engine.settings.wallpaper = crate::settings::WallpaperPick::Default;
        engine.reload_wallpaper(None);
        let mosaic = |engine: &Engine, theme| slot_ui::mosaic_native(engine.active, theme, slot_ui::MosaicLook::SHARP).unwrap();
        // Dark: the dark mosaic, the status line white over it.
        assert_eq!(engine.settings.appearance, crate::settings::Appearance::DARK);
        assert_eq!(engine.wallpaper_top_luma, Some(slot_ui::top_line_luma(
            &mosaic(&engine, slot_ui::themes::named("dark").unwrap()), slot_ui::native_w())));
        assert!(!engine.top_line_dark_ink());
        // Dark > OLED > Light: the cream mosaic, the line black.
        engine.cycle_appearance(true);
        engine.cycle_appearance(true);
        assert_eq!(engine.wallpaper_top_luma, Some(slot_ui::top_line_luma(
            &mosaic(&engine, slot_ui::themes::named("light").unwrap()), slot_ui::native_w())));
        assert!(engine.top_line_dark_ink());
        // Every shelf gets its own mosaic, the one on screen first.
        assert!(engine.shelf_wallpaper_rx.is_some());
        // Light's cream: the shelf's name, letter and title in dark ink.
        assert!(engine.shelf_ink().is_some());
        // Original: light on the GBA, white words over the Mega Drive's grey.
        engine.cycle_appearance(true);
        assert_eq!(engine.settings.appearance, crate::settings::Appearance::ORIGINAL);
        assert_eq!(engine.active, 0);
        assert!(engine.shelf_ink().is_some());
        engine.active = 5;
        assert!(engine.shelf_ink().is_none());
        engine.active = 0;
        // Dark: white words.
        engine.cycle_appearance(true);
        assert!(engine.shelf_ink().is_none());
    }

    #[test]
    fn no_wallpaper_shows_each_theme_s_colour() {
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, Some(&entries())).unwrap();
        let corner = |engine: &mut Engine| {
            for _ in 0..30 {
                engine.draw(0, || {});
                std::thread::sleep(std::time::Duration::from_millis(12));
            }
            let rgba = engine.gpu.read_frame();
            let (w, _) = panel_size();
            let at = (40 * w as usize + 4) * 4;
            [rgba[at], rgba[at + 1], rgba[at + 2]]
        };
        let f = |c: [f32; 4]| [0, 1, 2].map(|i| (c[i] * 255.0).round() as u8);
        // From the wood wallpaper, as on a handheld (the 2.4.0-menus6 Theme
        // choice kept drawing the image it left), to None.
        engine.settings.wallpaper = crate::settings::WallpaperPick::Slot;
        engine.reload_wallpaper(None);
        assert!(engine.wallpaper_texture.is_some());
        let wood = corner(&mut engine);
        engine.settings.wallpaper = crate::settings::WallpaperPick::None;
        engine.reload_wallpaper(None);
        assert_ne!(corner(&mut engine), wood);
        assert_eq!(corner(&mut engine), f(menu_style::DARK_SHELF));
        assert!(!engine.top_line_dark_ink());
        // Dark > OLED: black.
        engine.cycle_appearance(true);
        assert_eq!(corner(&mut engine), [0, 0, 0]);
        // Light: cream, the words over it dark.
        engine.cycle_appearance(true);
        assert_eq!(corner(&mut engine), slot_ui::themes::named("light").unwrap().palette(0).unwrap().shelf);
        assert!(engine.top_line_dark_ink() && engine.shelf_ink().is_some());
        // Original on a GBA shelf: lavender.
        engine.cycle_appearance(true);
        assert_eq!(corner(&mut engine), slot_ui::themes::named("original").unwrap().palette(6).unwrap().shelf);
        assert!(engine.shelf_ink().is_some());
        // Any image chosen covers the colour again.
        engine.settings.wallpaper = crate::settings::WallpaperPick::Slot;
        engine.settings.wallpaper_look.blur = 60;
        engine.reload_wallpaper(None);
        assert_ne!(corner(&mut engine), slot_ui::themes::named("original").unwrap().palette(6).unwrap().shelf);
        assert!(engine.shelf_ink().is_none());
        // Left goes back the same way: Light.
        engine.cycle_appearance(false);
        assert_eq!(engine.settings.appearance, crate::settings::Appearance::LIGHT);
        engine.cycle_appearance(false);
        engine.cycle_appearance(false);
        assert_eq!(engine.settings.appearance, crate::settings::Appearance::DARK);
    }

    #[test]
    fn insert_and_eject_hold_on_the_shelf_s_own_colour() {
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, Some(&entries())).unwrap();
        let ground = |engine: &mut Engine| {
            engine.update_menu_palette();
            let mut scene = Vec::new();
            engine.push_hold_scene(&mut scene);
            match scene.first() { Some(Draw::Rect { colour, .. }) => *colour, _ => panic!("no ground") }
        };
        engine.settings.wallpaper = crate::settings::WallpaperPick::None;
        engine.reload_wallpaper(None);
        assert_eq!(ground(&mut engine), menu_style::DARK_SHELF);
        // Dark > OLED > Light > Original: each the shelf's colour, no dark
        // flash between a game and a light shelf.
        for _ in 0..3 {
            engine.cycle_appearance(true);
            assert_eq!(ground(&mut engine), menu_style::shelf_ground());
        }
        // An image is drawn under the cart, as on the shelf: no dark screen.
        engine.settings.wallpaper = crate::settings::WallpaperPick::Slot;
        engine.settings.wallpaper_look.blur = 60;
        engine.reload_wallpaper(None);
        let tex = engine.active_wallpaper().unwrap().0;
        let mut scene = Vec::new();
        engine.push_hold_scene(&mut scene);
        assert!(matches!(scene.get(1), Some(Draw::Tex { tex: t, x, y, .. }) if *t == tex && *x == 0.0 && *y == 0.0),
            "{:?}", scene.get(1));
    }

    fn entries() -> Vec<RomEntry> {
        let json: Vec<String> = ["Pokemon Emerald", "Metroid Fusion"].iter().map(|n| format!(
            r#"{{"title":"{n}","platform":"GBA","uri":"content://roms/{n}.gba","code":"AXXE"}}"#)).collect();
        serde_json::from_str(&format!("[{}]", json.join(","))).unwrap()
    }

    fn shoot(engine: &mut Engine, dir: &std::path::Path, name: &str) {
        for _ in 0..40 {
            engine.draw(0, || {});
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        save(engine, dir, name);
    }

    fn save(engine: &Engine, dir: &std::path::Path, name: &str) {
        let rgba = engine.gpu.read_frame();
        let (w, h) = panel_size();
        let file = std::io::BufWriter::new(std::fs::File::create(dir.join(name)).unwrap());
        let mut enc = png::Encoder::new(file, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&rgba).unwrap();
    }

    #[test]
    fn render_menus() {
        let Ok(dir) = std::env::var("SCRATCH_MENUS") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        // $SCRATCH_PANEL: another panel than the KONKR's, as "1240x1080".
        if let Some((w, h)) = std::env::var("SCRATCH_PANEL").ok().as_deref()
            .and_then(|size| size.split_once('x'))
            .and_then(|(w, h)| Some((w.parse::<u64>().ok()?, h.parse::<u64>().ok()?))) {
            PANEL_SIZE.store(w << 32 | h, Ordering::Release);
        }
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, Some(&entries())).unwrap();
        shoot(&mut engine, &dir, "00_home.png");
        let pages: Vec<(&str, ShelfOverlay)> = vec![
            ("01_menu", ShelfOverlay::Menu { row: 1 }),
            ("02_library_top", ShelfOverlay::Library { row: 0 }),
            ("03_library_end", ShelfOverlay::Library { row: 5 }),
            ("03_saves_states", ShelfOverlay::SavesStates { row: 3 }),
            ("04_settings", ShelfOverlay::Settings { row: 1 }),
            ("05_systems", ShelfOverlay::ScreenSettings { row: 0 }),
            ("06_gba_top", ShelfOverlay::ScreenSystemSettings { platform: Platform::Gba, row: 1 }),
            ("07_gba_mid", ShelfOverlay::ScreenSystemSettings { platform: Platform::Gba, row: 5 }),
            ("08_interface", ShelfOverlay::GeneralSettings { row: 2 }),
            ("09_status_bar", ShelfOverlay::InterfaceSettings { row: 0 }),
            ("09_wallpaper", ShelfOverlay::WallpaperSettings { row: 0 }),
            ("10_about", ShelfOverlay::About { row: 0 }),
            ("11_controls", ShelfOverlay::ControlsSettings { row: 0 }),
            ("12_hotkeys", ShelfOverlay::Hotkeys { row: 5 }),
        ];
        for (name, overlay) in pages {
            engine.overlay = overlay;
            shoot(&mut engine, &dir, &format!("{name}.png"));
        }
        *super::super::textures_page::TEXTURES_LIST.lock().unwrap() = Some([("BANJO-KAZOOIE", "61 MB"),
            ("Mario Kart 64", "PAUSED"), ("Super Mario 64", "ON"), ("Super Smash Bros.", "UPDATE"),
            ("The Legend of Zelda - Majora's Mask", "1.1 GB")].map(|(title, value)|
            super::super::textures_page::TextureRow { id: title.into(), title: title.into(), value: value.into() }).to_vec());
        engine.open_textures(ShelfOverlay::Settings { row: 0 });
        shoot(&mut engine, &dir, "12_hd_textures.png");
        // A long page on its way down a row.
        engine.overlay = ShelfOverlay::Library { row: 4 };
        shoot(&mut engine, &dir, "13_slide_a.png");
        engine.overlay = ShelfOverlay::Library { row: 5 };
        for _ in 0..3 {
            engine.draw(0, || {});
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        save(&engine, &dir, "14_slide_b.png");
        engine.overlay = ShelfOverlay::GameMenu { row: 0 };
        shoot(&mut engine, &dir, "15_game_menu.png");
    }

    /// $SCRATCH_SYSTEMS (3.0 visuals preview): each new system's shelf,
    /// then its cart opened on its board where it opens, in Dark and Light.
    #[test]
    fn render_new_systems() {
        let Ok(dir) = std::env::var("SCRATCH_SYSTEMS") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some((w, h)) = std::env::var("SCRATCH_PANEL").ok().as_deref()
            .and_then(|size| size.split_once('x'))
            .and_then(|(w, h)| Some((w.parse::<u64>().ok()?, h.parse::<u64>().ok()?))) {
            PANEL_SIZE.store(w << 32 | h, Ordering::Release);
        }
        let carts: [(&str, &str, &str); 17] = [
            ("SMS", "Alex Kidd in Miracle World (USA, Europe)", "sms"),
            ("SMS", "Hokuto no Ken (Japan)", "sms"),
            ("SMS", "Bomb Jack (Japan)", "sms"),
            ("GG", "Sonic The Hedgehog (World)", "gg"),
            ("GG", "Micro Machines (Europe)", "gg"),
            ("GG", "Coca-Cola Kid (Japan)", "gg"),
            ("NGP", "SNK vs. Capcom - The Match of the Millennium (World)", "ngc"),
            ("NGP", "Metal Slug - 1st Mission (World)", "ngp"),
            ("NGP", "Sonic the Hedgehog - Pocket Adventure (World)", "ngc"),
            ("WS", "Final Fantasy (Japan)", "wsc"),
            ("WS", "Gunpey (Japan)", "ws"),
            ("WS", "Klonoa - Moonlight Museum (Japan)", "ws"),
            ("LYNX", "California Games (USA, Europe)", "lnx"),
            ("LYNX", "Chip's Challenge (USA, Europe)", "lnx"),
            ("POKEMINI", "Pokemon Pinball Mini (USA)", "min"),
            ("POKEMINI", "Pokemon Party Mini (Europe)", "min"),
            ("POKEMINI", "Pokemon Puzzle Collection (Europe)", "min"),
        ];
        let json: Vec<String> = carts.iter().enumerate().map(|(i, (p, t, e))| format!(
            r#"{{"title":"{t}","filename":"{t}.{e}","platform":"{p}","uri":"content://roms/{i}.{e}"}}"#)).collect();
        let entries: Vec<RomEntry> = serde_json::from_str(&format!("[{}]", json.join(","))).unwrap();
        let _surface = slot_gfx::TestEgl::new();
        menu_style::set_palette(None);
        menu_style::set_oled(false);
        let mut engine = Engine::new(1, Some(&entries)).unwrap();
        engine.settings.show_titles = true;
        engine.settings.wallpaper = crate::settings::WallpaperPick::Default;
        // Dark, then Light (Dark > OLED > Light), then Original.
        for (theme, steps) in [("dark", 0), ("light", 2), ("original", 1)] {
            for _ in 0..steps { engine.cycle_appearance(true); }
            engine.reload_wallpaper(None);
            for (n, platform) in [Platform::Sms, Platform::Gg, Platform::Ngp, Platform::Ws,
                Platform::Lynx, Platform::Pokemini].into_iter().enumerate() {
                let rack = platform as usize;
                engine.active = rack;
                for at in 0..engine.shelves[rack].carts.len() {
                    engine.shelves[rack].select(at);
                    shoot(&mut engine, &dir, &format!("{theme}_{n}_{}_{at}.png", platform.system().dir));
                    if theme == "dark" && slot_ui::cart_opens(&engine.shelves[rack].carts[at]) {
                        engine.open_core_picker();
                        for _ in 0..90 { engine.draw(0, || {}); std::thread::sleep(std::time::Duration::from_millis(16)); }
                        save(&engine, &dir, &format!("{theme}_{n}_{}_{at}_open.png", platform.system().dir));
                        engine.picker = None;
                        engine.overlay = ShelfOverlay::None;
                    }
                }
            }
        }
    }

    /// $SCRATCH_NEOGEO_PCE (3.2 preview): the Neo Geo's and PC Engine's
    /// shelves in Dark, Light and Original, and each cart opened on its
    /// board in Dark (the file's core only: one chip lit).
    #[test]
    fn render_neogeo_pce() {
        let Ok(dir) = std::env::var("SCRATCH_NEOGEO_PCE") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let entries: Vec<RomEntry> = serde_json::from_str(r#"[
            {"title":"mslug","filename":"mslug.zip","platform":"NEOGEO","uri":"content://roms/0.zip","rom_ext":"zip"},
            {"title":"kof98","filename":"kof98.neo","platform":"NEOGEO","uri":"content://roms/1.neo","rom_ext":"neo"},
            {"title":"Bonk's Adventure (USA)","filename":"Bonk's Adventure (USA).pce","platform":"PCE","uri":"content://roms/2.pce","rom_ext":"pce"},
            {"title":"Daimakaimura (Japan)","filename":"Daimakaimura (Japan).sgx","platform":"PCE","uri":"content://roms/3.sgx","rom_ext":"sgx"}
        ]"#).unwrap();
        let _surface = slot_gfx::TestEgl::new();
        menu_style::set_palette(None);
        menu_style::set_oled(false);
        crate::library::LIBRARY.lock().unwrap().entries = Some(std::sync::Arc::new(entries.clone()));
        let mut engine = Engine::new(1, Some(&entries)).unwrap();
        engine.settings.show_titles = true;
        engine.settings.wallpaper = crate::settings::WallpaperPick::Default;
        for (theme, steps) in [("dark", 0), ("light", 2), ("original", 1)] {
            for _ in 0..steps { engine.cycle_appearance(true); }
            engine.reload_wallpaper(None);
            for platform in [Platform::NeoGeo, Platform::Pce] {
                let rack = platform as usize;
                engine.active = rack;
                for at in 0..engine.shelves[rack].carts.len() {
                    engine.shelves[rack].select(at);
                    shoot(&mut engine, &dir, &format!("{theme}_{}_{at}.png", platform.system().dir));
                    if theme == "dark" {
                        engine.open_core_picker();
                        for _ in 0..90 { engine.draw(0, || {}); std::thread::sleep(std::time::Duration::from_millis(16)); }
                        save(&engine, &dir, &format!("{theme}_{}_{at}_open.png", platform.system().dir));
                        engine.picker = None;
                        engine.overlay = ShelfOverlay::None;
                    }
                }
            }
        }
    }

    /// An Android game is asked of Android once its cart is seated, and
    /// its cart comes out when the game comes back.
    #[test]
    fn an_android_game_starts_once_seated_and_comes_out_on_return() {
        let entries: Vec<RomEntry> = serde_json::from_str(r#"[
            {"title":"Space Game","filename":"com.example.space","platform":"ANDROID","uri":"android-app:com.example.space"}
        ]"#).unwrap();
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, Some(&entries)).unwrap();
        engine.active = Platform::Android as usize;
        assert_eq!(engine.shelves[engine.active].carts.len(), 1);
        assert!(engine.key_carousel_press(96));
        assert!(engine.inserted && engine.awaiting_game && !engine.android_handed);
        let uri = "android-app:com.example.space";
        let asked = || REQUEST.lock().unwrap().as_deref() == Some(uri);
        assert!(!asked(), "not before the cart is seated");
        engine.open_core_during_insert();
        assert!(!engine.android_handed);
        engine.insert_started = Some(Instant::now() - std::time::Duration::from_secs(1));
        engine.open_core_during_insert();
        // Seated: its screen comes on first, as a game's; then Android.
        assert!(engine.android_powering && !engine.android_handed && !asked());
        engine.step_android_screen(SCREEN_POWER_ON_S / 2.0);
        assert!(!asked() && engine.screen_power > 0.4 && engine.screen_power < 0.6);
        engine.step_android_screen(SCREEN_POWER_ON_S);
        assert!(engine.android_handed && !engine.android_powering && asked());
        // A short A: the game as Android left it.
        assert!(!ANDROID_FRESH.swap(false, std::sync::atomic::Ordering::AcqRel));
        // Asked once only.
        *REQUEST.lock().unwrap() = None;
        engine.open_core_during_insert();
        engine.step_android_screen(0.1);
        assert!(!asked());
        // The RG Rotate shut over it: slot. back for the cover, NOW
        // PLAYING over the game's last picture, the cart seated.
        *ANDROID_PICTURE.lock().unwrap() = Some((vec![9; 4 * 4 * 4], 4, 4));
        engine.handle(Input::LidCover(true, true));
        assert!(engine.android_lid && engine.inserted && engine.android_handed);
        assert!(engine.android_since.is_none());
        assert!(engine.step_android_lid());
        assert!(ANDROID_PICTURE.lock().unwrap().is_none());
        engine.on_lid_step();
        assert!(engine.inserted && engine.android_handed && !asked());
        // Opened: once the cover is gone, Android has the game again, as
        // it was (not afresh), and the cart stays seated.
        engine.handle(Input::LidCover(false, true));
        assert!(!engine.step_android_lid());
        assert!(asked() && !engine.android_lid && engine.android_handed && engine.inserted);
        assert!(engine.android_since.is_some());
        assert!(!ANDROID_FRESH.swap(false, std::sync::atomic::Ordering::AcqRel));
        assert!(!engine.step_android_lid(), "asked once");
        *REQUEST.lock().unwrap() = None;
        // Back: the screen stays on through Android's transition, then
        // goes off as a game's, and the cart comes out.
        // The game's last picture, taken by slot.'s service, on its screen.
        *ANDROID_PICTURE.lock().unwrap() = Some((vec![9; 4 * 4 * 4], 4, 4));
        engine.handle(Input::AndroidReturn);
        assert!(engine.inserted && engine.android_handed && engine.screen_power == 1.0);
        assert!(ANDROID_PICTURE.lock().unwrap().is_none());
        engine.step_android_screen(0.016);
        assert!(engine.inserted && !engine.exiting_screen);
        // A picture read after the return still reaches the screen, on.
        *ANDROID_PICTURE.lock().unwrap() = Some((vec![9; 4 * 4 * 4], 4, 4));
        engine.step_android_screen(0.016);
        assert!(ANDROID_PICTURE.lock().unwrap().is_none());
        engine.android_back_at = Some(Instant::now() - std::time::Duration::from_secs_f32(ANDROID_BACK_S));
        engine.step_android_screen(0.016);
        assert!(!engine.inserted && !engine.awaiting_game && !engine.android_handed);
        assert!(engine.exiting_screen && engine.eject_sound_armed);
        engine.exiting_screen = false;
        engine.eject_hold_remaining = 0.0;
        // SELECT has no core to offer it.
        assert!(engine.key_carousel_press(109));
        assert!(engine.picker.is_none());
    }

    /// $SCRATCH_APPS: the APPS page, in Dark and Light, a row down, and
    /// with Set as Home chosen; the icons plain squares.
    #[test]
    fn render_apps() {
        use super::super::apps_page::{AppEntry, AppIcon, APPS_LIST, APP_ICONS};
        let Ok(dir) = std::env::var("SCRATCH_APPS") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some((w, h)) = std::env::var("SCRATCH_PANEL").ok().as_deref()
            .and_then(|size| size.split_once('x'))
            .and_then(|(w, h)| Some((w.parse::<u64>().ok()?, h.parse::<u64>().ok()?))) {
            PANEL_SIZE.store(w << 32 | h, Ordering::Release);
        }
        let names = ["Sonic Mania", "Alto's Odyssey", "Mindustry", "RetroArch", "ES-DE", "PPSSPP", "YouTube",
            "Chrome", "Files", "Settings", "Play Store", "Camera", "Gallery", "Clock", "Calculator", "Moonlight"];
        let colours = [[32, 92, 200], [222, 128, 70], [70, 70, 80], [40, 40, 48], [150, 40, 40], [40, 110, 180],
            [200, 30, 30], [60, 140, 80]];
        let list: Vec<AppEntry> = names.iter().enumerate().map(|(i, n)| AppEntry {
            label: n.to_string(), package: format!("p{i}"), game: i < 3 }).collect();
        for i in 0..names.len() {
            let side = 160u32;
            let c = colours[i % colours.len()];
            let mut rgba = vec![0u8; (side * side * 4) as usize];
            for y in 0..side { for x in 0..side {
                // A rounded square, as many launchers mask icons.
                let (dx, dy) = ((x as f32 - 79.5).abs() - 50.0, (y as f32 - 79.5).abs() - 50.0);
                let d = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
                if d <= 30.0 {
                    let o = ((y * side + x) * 4) as usize;
                    rgba[o..o + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
                }
            }}
            if i == 4 { continue; } // one still on its way
            APP_ICONS.lock().unwrap().insert(format!("p{i}"), AppIcon { stamp: 1, rgba, w: side, h: side, serial: i as u64 + 1 });
        }
        let _surface = slot_gfx::TestEgl::new();
        for (theme, steps) in [("dark", 0), ("light", 2)] {
            menu_style::set_palette(None);
            menu_style::set_oled(false);
            let mut engine = Engine::new(1, Some(&entries())).unwrap();
            for _ in 0..steps { engine.cycle_appearance(true); }
            *APPS_LIST.lock().unwrap() = Some(list.clone());
            engine.open_apps();
            shoot(&mut engine, &dir, &format!("{theme}_apps.png"));
            for key in [20, 20, 20, 22] {
                engine.handle(Input::Key(key, true));
                engine.handle(Input::Key(key, false));
            }
            shoot(&mut engine, &dir, &format!("{theme}_apps_down.png"));
            engine.apps.cursor = 0;
            engine.open_apps();
            engine.handle(Input::Key(19, true));
            shoot(&mut engine, &dir, &format!("{theme}_apps_home.png"));
        }
    }

    /// $SCRATCH_ANDROID: the Android shelf in each theme.
    #[test]
    fn render_android() {
        let Ok(dir) = std::env::var("SCRATCH_ANDROID") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let entries: Vec<RomEntry> = serde_json::from_str(r#"[
            {"title":"Space Game","filename":"com.example.space","platform":"ANDROID","uri":"android-app:com.example.space"},
            {"title":"Racing Rivals","filename":"com.example.race","platform":"ANDROID","uri":"android-app:com.example.race"}
        ]"#).unwrap();
        let _surface = slot_gfx::TestEgl::new();
        menu_style::set_palette(None);
        menu_style::set_oled(false);
        crate::library::LIBRARY.lock().unwrap().entries = Some(std::sync::Arc::new(entries.clone()));
        let mut engine = Engine::new(1, Some(&entries)).unwrap();
        engine.settings.show_titles = true;
        engine.settings.wallpaper = crate::settings::WallpaperPick::Default;
        for (theme, steps) in [("dark", 0), ("light", 2), ("original", 1)] {
            for _ in 0..steps { engine.cycle_appearance(true); }
            engine.reload_wallpaper(None);
            engine.active = Platform::Android as usize;
            shoot(&mut engine, &dir, &format!("{theme}_android.png"));
        }
        // Settings > Systems > Android.
        engine.overlay = ShelfOverlay::ScreenSystemSettings { platform: Platform::Android, row: 2 };
        shoot(&mut engine, &dir, "settings_android.png");
        *ANDROID_HOME_NAME.lock().unwrap() = "QuickStep".into();
        ANDROID_STATUS.store(1, Ordering::Release);
        engine.overlay = ShelfOverlay::ScreenSystemSettings { platform: Platform::Android, row: 3 };
        shoot(&mut engine, &dir, "settings_android_mode.png");
        engine.overlay = ShelfOverlay::ScreenSystemSettings { platform: Platform::Android, row: 4 };
        shoot(&mut engine, &dir, "settings_android_home.png");
        ANDROID_STATUS.store(3, Ordering::Release);
        shoot(&mut engine, &dir, "settings_android_home_slot.png");
        ANDROID_STATUS.store(0, Ordering::Release);
        engine.overlay = ShelfOverlay::None;
        // The insert, the screen on, Android's turn, back, off and out;
        // the last game's look (here Agb001 and a CRT's) left behind.
        engine.gpu.set_screen_effect(slot_gfx::ScreenEffect::Agb001);
        engine.gpu.set_crt(0.5, 0.5);
        engine.active = Platform::Android as usize;
        assert!(engine.key_carousel_press(96));
        let mut at = 0;
        let mut frames = |engine: &mut Engine, n: usize, at: &mut usize| for _ in 0..n {
            engine.draw(0, || {});
            save(engine, &dir, &format!("seq_{:03}.png", *at));
            *at += 1;
            std::thread::sleep(std::time::Duration::from_millis(16));
        };
        frames(&mut engine, 75, &mut at);
        assert!(engine.android_handed);
        *REQUEST.lock().unwrap() = None;
        // A game's last picture: bands of colour across the panel.
        let (w, h) = (960u32, 640u32);
        let picture = (0..w * h).flat_map(|i| {
            let (x, y) = (i % w, i / w);
            [(x * 255 / w) as u8, (y * 255 / h) as u8, if (x / 120 + y / 80) % 2 == 0 { 220 } else { 40 }, 255]
        }).collect();
        *ANDROID_PICTURE.lock().unwrap() = Some((picture, w, h));
        engine.handle(Input::AndroidReturn);
        frames(&mut engine, 90, &mut at);
    }

    /// $SCRATCH_STUDIO (preview): Cart Studio on the panel in
    /// $SCRATCH_PANEL, a row at a time.
    #[test]
    fn render_studio() {
        let Ok(dir) = std::env::var("SCRATCH_STUDIO") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some((w, h)) = std::env::var("SCRATCH_PANEL").ok().as_deref()
            .and_then(|size| size.split_once('x'))
            .and_then(|(w, h)| Some((w.parse::<u64>().ok()?, h.parse::<u64>().ok()?))) {
            PANEL_SIZE.store(w << 32 | h, Ordering::Release);
        }
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, Some(&entries())).unwrap();
        engine.open_cart_studio();
        for _ in 0..60 { engine.draw(0, || {}); std::thread::sleep(std::time::Duration::from_millis(16)); }
        for row in 0..4 {
            if let Some(studio) = engine.studio.as_mut() { studio.row = row; }
            shoot(&mut engine, &dir, &format!("studio_{row}.png"));
        }
    }

    /// $SCRATCH_CAPTIONS (preview): long game names under their carts, in
    /// Cart Studio and on RomM's page, on the panel in $SCRATCH_PANEL.
    #[test]
    fn render_captions() {
        let Ok(dir) = std::env::var("SCRATCH_CAPTIONS") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some((w, h)) = std::env::var("SCRATCH_PANEL").ok().as_deref()
            .and_then(|size| size.split_once('x'))
            .and_then(|(w, h)| Some((w.parse::<u64>().ok()?, h.parse::<u64>().ok()?))) {
            PANEL_SIZE.store(w << 32 | h, Ordering::Release);
        }
        let names = ["Adventures of Batman & Robin, The", "007 - NightFire",
            "2 Games in 1 - Dr. Mario + Puzzle League", "3 Games in 1! - SpongeBob SquarePants - Battle for Bikini Bottom + The Movie",
            "3 Game Pack! - The Game of Life + Payday + Yahtzee", "3 Games in One! - Yars' Revenge + Asteroids + Pong",
            "Pokemon Emerald"];
        let mut json: Vec<String> = names.iter().enumerate().map(|(i, n)| format!(
            r#"{{"title":"{n}","platform":"GBA","uri":"content://roms/g{i}.gba","code":"AXXE"}}"#)).collect();
        // A tall cart (NES) with a long name: less room under it.
        json.push(r#"{"title":"Teenage Mutant Ninja Turtles II - The Arcade Game","platform":"NES","uri":"content://roms/tmnt2.nes"}"#.into());
        let entries: Vec<RomEntry> = serde_json::from_str(&format!("[{}]", json.join(","))).unwrap();
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, Some(&entries)).unwrap();
        let shelf = &mut engine.shelves[engine.active];
        if let Some(at) = shelf.carts.iter().position(|c| slot_ui::label_text(c).to_uppercase().contains("BATMAN")) { shelf.select(at); }
        engine.open_cart_studio();
        for _ in 0..60 { engine.draw(0, || {}); std::thread::sleep(std::time::Duration::from_millis(16)); }
        shoot(&mut engine, &dir, "studio.png");
        engine.studio = None;
        engine.overlay = ShelfOverlay::None;
        if let Some(nes) = engine.shelves.iter().position(|s| s.carts.iter().any(|c| slot_ui::label_text(c).to_uppercase().contains("TURTLES"))) {
            engine.active = nes;
            let at = engine.shelves[nes].carts.iter().position(|c| slot_ui::label_text(c).to_uppercase().contains("TURTLES")).unwrap();
            engine.shelves[nes].select(at);
            engine.open_cart_studio();
            for _ in 0..60 { engine.draw(0, || {}); std::thread::sleep(std::time::Duration::from_millis(16)); }
            shoot(&mut engine, &dir, "studio_tall.png");
            engine.studio = None;
            engine.overlay = ShelfOverlay::None;
        }
        engine.open_romm();
        let romm: Vec<String> = names.iter().enumerate().map(|(i, n)| format!(
            r#"{{"id":{},"platform":"GBA","title":"{n} (USA)","label":""}}"#, i + 1)).collect();
        let catalog: Vec<super::romm::RommEntry> = serde_json::from_str(&format!("[{}]", romm.join(","))).unwrap();
        engine.handle(Input::RommCatalog(catalog));
        for _ in 0..60 { engine.draw(0, || {}); std::thread::sleep(std::time::Duration::from_millis(16)); }
        shoot(&mut engine, &dir, "romm.png");
        if let Some(page) = engine.romm.as_mut() { page.cursor = 3; }
        for _ in 0..90 { engine.draw(0, || {}); std::thread::sleep(std::time::Duration::from_millis(16)); }
        shoot(&mut engine, &dir, "romm_chosen.png");
    }

    /// The KONKR Pocket Advance is told by its 960x640 panel: another
    /// handheld with that panel still gets its own maker's logo.
    #[test]
    fn a_handheld_with_the_konkrs_screen_keeps_its_own_name_on_the_label() {
        assert!(!another_handheld("ARBOR ARBOR", "GT78-VN"));
        assert!(!another_handheld("", ""));
        assert!(!another_handheld("KONKR", "Pocket Advance"));
        assert!(another_handheld("Anbernic", "RG 477M"));
        assert!(another_handheld("Moorechip", "Retroid Pocket Classic"));
        assert!(another_handheld("KONKR", "Pocket BLOCK"));
    }

    /// $SCRATCH_ROTATE: the RG Rotate's pages and its closed covers.
    #[test]
    fn render_rotate() {
        let Ok(dir) = std::env::var("SCRATCH_ROTATE") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        PANEL_SIZE.store(720 << 32 | 720, Ordering::Release);
        *DEVICE_NAME.lock().unwrap() = ("Anbernic RG Rotate".into(), "RG Rotate".into(), "Anbernic".into());
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, Some(&entries())).unwrap();
        *SYSTEM_STATUS.lock().unwrap() = SystemStatus { clock: "21:42".into(), date: "Sat 14 Nov".into(),
            battery: Some(Battery { percent: 76, charge: Charge::Discharging }) };
        SYSTEM_STATUS_REV.fetch_add(1, Ordering::Release);
        shoot(&mut engine, &dir, "00_home.png");
        engine.overlay = ShelfOverlay::Settings { row: 5 };
        shoot(&mut engine, &dir, "01_settings.png");
        engine.overlay = ShelfOverlay::RotateSettings { row: 0 };
        shoot(&mut engine, &dir, "02_handheld.png");
        engine.overlay = ShelfOverlay::InterfaceSettings { row: 0 };
        shoot(&mut engine, &dir, "03_status_bar.png");
        engine.overlay = ShelfOverlay::None;
        for (mode, name) in [(0, "drifting_shelf"), (1, "last_played"), (2, "random_cart"), (3, "black"),
            (4, "digital_clock"), (5, "analog_clock")] {
            engine.settings.rotate_shelf_cover = mode;
            engine.handle(Input::LidCover(true, false));
            // Halfway through the close, then closed.
            for _ in 0..12 { engine.draw(0, || {}); std::thread::sleep(std::time::Duration::from_millis(16)); }
            save(&engine, &dir, &format!("1{mode}_{name}_closing.png"));
            shoot(&mut engine, &dir, &format!("1{mode}_{name}.png"));
            engine.handle(Input::LidCover(false, false));
            shoot(&mut engine, &dir, &format!("1{mode}_{name}_open.png"));
        }
        // In a game, Inserted Cart: drawn straight (no game runs here), on
        // charge so the bolt shows too.
        *SYSTEM_STATUS.lock().unwrap() = SystemStatus { clock: "21:42".into(), date: "Sat 14 Nov".into(),
            battery: Some(Battery { percent: 76, charge: Charge::Charging }) };
        SYSTEM_STATUS_REV.fetch_add(1, Ordering::Release);
        shoot(&mut engine, &dir, "20_home_charging.png");
        for (mode, name) in [(0, "inserted"), (1, "full_cart")] {
            engine.settings.rotate_game_cover = mode;
            engine.lid_covered = true;
            engine.lid_t = 1.0;
            engine.draw_lid_game();
            save(&engine, &dir, &format!("2{}_game_{name}.png", mode + 1));
        }
        engine.lid_covered = false;
        engine.lid_t = 0.0;
    }

    /// The Rotate's lid closing over a game, frame by frame, for each game
    /// cover, into $SCRATCH_LID (beta42 preview). A test picture stands for
    /// the game.
    #[test]
    fn render_lid() {
        let Ok(dir) = std::env::var("SCRATCH_LID") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some((w, h)) = std::env::var("SCRATCH_PANEL").ok().as_deref()
            .and_then(|size| size.split_once('x'))
            .and_then(|(w, h)| Some((w.parse::<u64>().ok()?, h.parse::<u64>().ok()?))) {
            PANEL_SIZE.store(w << 32 | h, Ordering::Release);
        }
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, Some(&entries())).unwrap();
        let mut game = vec![0u8; 240 * 160 * 4];
        for y in 0..160 {
            for x in 0..240 {
                let i = (y * 240 + x) * 4;
                let tile = ((x / 20) + (y / 20)) % 2 == 0;
                game[i] = (x * 255 / 240) as u8;
                game[i + 1] = if tile { 200 } else { 90 };
                game[i + 2] = (y * 255 / 160) as u8;
                game[i + 3] = 255;
            }
        }
        engine.gpu.upload_game(&game);
        engine.lid_covered = true;
        for (mode, name) in [(0, "inserted"), (1, "full_cart")] {
            engine.settings.rotate_game_cover = mode;
            for step in 0..=10 {
                engine.lid_t = step as f32 / 10.0;
                engine.draw_lid_game();
                save(&engine, &dir, &format!("{name}_{step:02}.png"));
            }
        }
        engine.lid_covered = false;
        engine.lid_t = 0.0;
    }

    /// Times slot.'s own work without a handheld (beta41): the cold
    /// renderer's steps, then every frame of a shelf switch, a scroll and
    /// the menu opening, with the build part's spans. Software GL makes the
    /// gpu part meaningless here; the CPU parts compare. $SCRATCH_BENCH on.
    #[test]
    fn bench_shelf() {
        if std::env::var("SCRATCH_BENCH").is_err() { return; }
        let json: Vec<String> = (0..250).map(|i| {
            let (platform, ext) = [("GBA", "gba"), ("GB", "gb"), ("GBC", "gbc")][i % 3];
            format!(r#"{{"title":"Game number {i} of the bench","platform":"{platform}","uri":"content://roms/g{i}.{ext}","code":"AXXE"}}"#)
        }).collect();
        let entries: Vec<RomEntry> = serde_json::from_str(&format!("[{}]", json.join(","))).unwrap();
        let _surface = slot_gfx::TestEgl::new();
        let started = std::time::Instant::now();
        let mut engine = Engine::new(1, Some(&entries)).unwrap();
        eprintln!("BENCH cold renderer {}ms", started.elapsed().as_millis());
        crate::frame_watch::set_hitch_ms(0.0);
        let run = |engine: &mut Engine, what: &str, frames: usize| {
            for i in 0..frames {
                let at = std::time::Instant::now();
                engine.draw(0, || {});
                let took = at.elapsed();
                eprint!("BENCH {what} #{i} ");
                crate::frame_watch::frame(took, crate::frame_watch::Moment::default());
                std::thread::sleep(std::time::Duration::from_millis(4));
            }
        };
        run(&mut engine, "settle", 30);
        for _ in 0..2 {
            engine.handle(Input::Key(103, true)); engine.handle(Input::Key(103, false));
            run(&mut engine, "shelf R1", 20);
        }
        engine.handle(Input::Key(102, true)); engine.handle(Input::Key(102, false));
        run(&mut engine, "shelf L1", 20);
        for _ in 0..6 {
            engine.handle(Input::Key(22, true)); engine.handle(Input::Key(22, false));
            run(&mut engine, "cart right", 6);
        }
        run(&mut engine, "still", 60);
        // Three labels arrive for carts on the shelf.
        let shelf = &engine.shelves[engine.active];
        let uris: Vec<String> = (0..3).map(|k| shelf.carts[(shelf.index + k) % shelf.carts.len()]
            .rom.to_string_lossy().into_owned()).collect();
        for uri in uris { engine.relabel.push_back(uri); }
        engine.last_cart_navigation = Instant::now() - std::time::Duration::from_secs(1);
        run(&mut engine, "label", 30);
        engine.handle(Input::Key(108, true)); engine.handle(Input::Key(108, false));
        run(&mut engine, "menu", 20);
        engine.overlay = ShelfOverlay::Settings { row: 1 };
        run(&mut engine, "settings", 20);
        crate::frame_watch::set_hitch_ms(50.0);
    }
}
