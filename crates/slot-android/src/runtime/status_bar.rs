//! What sits around the carts: the task pill, the battery and clock ink,
//! the footer text's colour and the system status.
use super::*;

impl Engine {
    /// The status bar's top line is inked black on a light wallpaper, white
    /// on a dark one, whatever the theme: the ground the carousel draws
    /// (the shelf's own wallpaper, else the chosen one, darkened by Wallpaper
    /// Tint; None is the dark ground). Siham 2026-11-11.
    pub(super) fn top_line_dark_ink(&self) -> bool {
        // None is the theme's own colour (menu_style::shelf_ground).
        if self.wallpaper_none() { return menu_style::shelf_takes_dark_ink(); }
        let Some((_, tint, luma)) = self.active_wallpaper() else { return false };
        luma.unwrap_or(0.0) * (1.0 - tint) > slot_ui::LIGHT_WALLPAPER
    }

    /// The crossed-eye badge for the shelf's ink: light disc on a dark
    /// shelf, dark disc on a light one.
    pub(super) fn hidden_badge(&mut self) -> Option<(slot_gfx::TexId, f32, f32)> {
        let light = self.shelf_ink().is_some();
        match self.hidden_badge {
            Some((tex, w, h, made)) if made == light => return Some((tex, w, h)),
            _ => {}
        }
        let face = slot_ui::hidden_badge_face(light);
        let tex = match self.hidden_badge {
            Some((tex, ..)) => { self.gpu.update_face(tex, &face); tex }
            None => self.gpu.create_face(&face),
        };
        self.hidden_badge = Some((tex, face.w as f32, face.h as f32, light));
        Some((tex, face.w as f32, face.h as f32))
    }

    /// The shelf's name, letter and game title in dark ink over the light
    /// colour Wallpaper None shows in Light, and Original's GBA and Game Boy
    /// Color; and over a light mosaic (Default, Default Blur: every one in
    /// Light, all but the Mega Drive's in Original. Siham 2026-11-18).
    pub(super) fn shelf_ink(&self) -> Option<slot_gfx::InkMap> {
        let ink = menu_style::DARK_INK.map(|v| v as f32 / 255.0);
        if self.wallpaper_none() {
            if !menu_style::shelf_takes_dark_ink() { return None; }
            let [r, g, b, _] = menu_style::shelf_ground();
            return Some(slot_gfx::InkMap { paper: [r, g, b], ink });
        }
        // A collection has no Platform index in mosaic_ground. Use the
        // actual effective wallpaper and its luminance, as its title and
        // editing legends must follow the same theme as system shelves.
        if self.active>=COLLECTION_BASE {
            if !self.effective_shelf_wallpaper(self.active).unwrap_or(&self.settings.wallpaper).is_mosaic() {
                if let Some((_,tint,Some(luma)))=self.active_wallpaper(){
                    return (luma*(1.0-tint)>slot_ui::LIGHT_WALLPAPER).then_some(slot_gfx::InkMap{paper:[luma;3],ink});
                }
                return menu_style::ink_map();
            }
            if let Some((_,tint,Some(luma)))=self.active_wallpaper(){
                return (luma*(1.0-tint)>0.5).then_some(slot_gfx::InkMap{paper:[luma;3],ink});
            }
            return menu_style::ink_map();
        }
        if !self.settings.wallpaper_on(self.active).is_mosaic() { return None; }
        let ground = slot_ui::mosaic_ground(self.active, self.settings.appearance.def())?
            .map(|v| v as f32 / 255.0);
        let light = 0.299 * ground[0] + 0.587 * ground[1] + 0.114 * ground[2] > 0.5;
        light.then_some(slot_gfx::InkMap { paper: ground, ink })
    }

    pub(super) fn refresh_task_pill(&mut self) {
        let rev = TASK_PILL_REV.load(Ordering::Acquire);
        if rev == self.task_pill_rev { return; }
        self.task_pill_rev = rev;
        let spec = TASK_PILL.lock().unwrap_or_else(|e| e.into_inner()).clone();
        self.task_pill = spec.lines().filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let kind = parts.next()?.parse::<u8>().ok()?;
            let progress = parts.next()?.parse::<f32>().ok()?;
            let words = parts.next()?.trim();
            (!words.is_empty()).then(|| (kind, progress, words.to_string()))
        }).collect();
    }

    /// The task the pill shows here: the first its own page doesn't show
    /// already (the copy and the scan on Library, the downloads on RomM's),
    /// with how many others run.
    pub(super) fn task_pill_now(&self) -> Option<(u8, f32, String, usize)> {
        let hidden = |kind: u8| match self.overlay {
            // The Library shows the copy in the pill now its row is bare
            // (beta17); slot. Folder shows it on its Location row instead.
            ShelfOverlay::Library { .. } => kind == TASK_SCAN,
            ShelfOverlay::Organizer { .. } if self.org_page == organizer_ui::OrgPage::Folder => kind == TASK_COPY,
            ShelfOverlay::Romm => kind == TASK_DOWNLOADS,
            _ => false,
        };
        let shown: Vec<&(u8, f32, String)> = self.task_pill.iter().filter(|t| !hidden(t.0)).collect();
        let first = shown.first()?;
        Some((first.0, first.1, first.2.clone(), shown.len() - 1))
    }

    /// The pill's texture now, made again only when what it says changes
    /// (its ring in 40 steps); its logical size.
    pub(super) fn task_pill_tex(&mut self, ink: Option<slot_gfx::InkMap>) -> Option<(u8, slot_gfx::TexId, f32, f32)> {
        self.refresh_task_pill();
        let (kind, progress, words, more) = self.task_pill_now()?;
        let filled = (progress >= 0.0).then(|| (progress.min(1.0) * 40.0).round() / 40.0);
        let success_ink = ink.map_or([255; 3], |map| map.ink.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
        let key = format!("{kind}|{words}|{more}|{filled:?}|{:?}",
            (kind == TASK_DONE).then_some(success_ink));
        if key != self.task_pill_key || self.task_pill_face.is_none() {
            let face = if kind == TASK_DONE {
                slot_ui::task_pill_success_face(&words, more, success_ink)
            } else {
                slot_ui::task_pill_face(&words, more, filled, kind == TASK_PROBLEM)
            };
            let tex = match self.task_pill_face {
                Some((tex, _, _)) => { self.gpu.update_face(tex, &face); tex }
                None => self.gpu.create_face(&face),
            };
            self.task_pill_face = Some((tex, face.w, face.h));
            self.task_pill_key = key;
        }
        self.task_pill_face.map(|(tex, w, h)| (kind, tex, w as f32, h as f32))
    }

    /// The pill at `x`, `y`, white or inked as `ink` (a problem stays red).
    pub(super) fn push_task_pill(kind: u8, tex: slot_gfx::TexId, x: f32, y: f32, w: f32, h: f32,
                      ink: Option<slot_gfx::InkMap>, out: &mut Vec<Draw>) {
        let ink = ink.filter(|_| kind != TASK_PROBLEM && kind != TASK_DONE);
        out.push(Draw::Ink(ink));
        out.push(Draw::Tex { x: x.round(), y, w, h, tex, alpha: 1.0 });
        out.push(Draw::Ink(None));
    }

    /// On the shelf: by the battery when they share the top line, else at
    /// the top right (below the icons when they hold that corner). The room
    /// it takes beside the battery, for the icons Android places there.
    pub(super) fn draw_shelf_task_pill(&mut self, clock_top: bool, icons_top: bool, battery_w: f32,
                            dark_ink: bool, out: &mut Vec<Draw>) -> f32 {
        let ink = dark_ink.then_some(slot_gfx::InkMap { paper: [0.0; 3], ink: [0.0; 3] });
        let Some((kind, tex, w, h)) = self.task_pill_tex(ink) else { return 0.0 };
        let margin = if out_w() < 640 { 12.0 } else { 24.0 };
        let (x, y, room) = if clock_top {
            // Before Wi-Fi and Bluetooth when they show (Android places them
            // 10.75 before the battery), else by the battery.
            let icons = STATUS_ICONS_W.load(Ordering::Acquire) as f32;
            if icons > 0.0 {
                (out_w() as f32 - margin - battery_w - 10.75 - icons - 12.0 - w, 14.0, 0.0)
            } else {
                (out_w() as f32 - margin - battery_w - 12.0 - w, 14.0, w + 12.0)
            }
        } else if icons_top {
            (out_w() as f32 - margin - w, 40.0, 0.0)
        } else {
            (out_w() as f32 - margin - w, 14.0, 0.0)
        };
        Self::push_task_pill(kind, tex, x, y, w, h, ink, out);
        room
    }

    /// Over a menu page: at the top right, in the page's colours.
    pub(super) fn draw_menu_task_pill(&mut self, out: &mut Vec<Draw>) {
        if self.game.is_some() || self.progress > 0.0
            // About: it would cover the version's label (Siham 2026-11-25).
            || matches!(self.overlay, ShelfOverlay::None | ShelfOverlay::CartStudio | ShelfOverlay::Shelves { .. }
                | ShelfOverlay::About { .. }) { return; }
        let ink = self.menu_ink();
        let Some((kind, tex, w, h)) = self.task_pill_tex(ink) else { return };
        let margin = if out_w() < 640 { 12.0 } else { 24.0 };
        Self::push_task_pill(kind, tex, out_w() as f32 - margin - w, 14.0, w, h, ink, out);
    }

    /// The grey of carts whose card is out, for the ground behind them: the
    /// shelf's own colour or mosaic as its words see it (the Mega Drive's
    /// dark Original mosaic takes the dark ground's grey), else the image's
    /// brightness, as the clock's ink.
    pub(super) fn missing_ink(&self) -> slot_gfx::InkMap {
        let light = if self.wallpaper_none() || self.settings.wallpaper_on(self.active).is_mosaic() {
            self.shelf_ink().is_some()
        } else { self.top_line_dark_ink() };
        if light { MISSING_INK_LIGHT } else { MISSING_INK_DARK }
    }

    /// The carts' ink while their card is out (most of the fade), for the
    /// paths that draw carts outside the shelf's own row: the core picker's
    /// neighbours and Cart Studio's flight (beta39: they showed in colour).
    pub(super) fn cart_ink(&self) -> Option<slot_gfx::InkMap> {
        (self.missing_mix > 0.5).then(|| self.missing_ink())
    }

    /// Black or white footer ink: the console bar's own (the GBA's with no
    /// cart yet), or the theme's over a custom-coloured bar.
    pub(super) fn footer_dark_ink(&self) -> bool {
        let shelf = &self.shelves[self.active];
        match self.slot_faces {
            Some(_) => slot_ui::bitmaps::console_slot_takes_dark_ink(
                shelf.carts.get(shelf.index).map_or(GBA_SLOT, slot_ui::bitmaps::console_slot_family),
                self.settings.appearance.bar_theme()),
            None => self.settings.appearance.def().light,
        }
    }

    pub(super) fn recolour_footer_text(&mut self) {
        self.recolour_footer_text_to(self.footer_dark_ink());
    }

    pub(super) fn recolour_footer_text_to(&mut self, dark: bool) {
        self.footer_inked_dark = dark;
        let ink = slot_ui::footer_ink(dark);
        if let Some(tex) = self.clock_texture {
            let face = slot_ui::word_ink(&self.clock_text, ink);
            self.gpu.update_face(tex, &face);
            self.clock_face = Printed::new(tex, face.w);
        }
        if let (Some(tex), Some(percent)) = (self.battery_texture, self.battery_percent) {
            let face = slot_ui::word_ink(&format!("{percent}%"), self.battery_ink(ink));
            self.gpu.update_face(tex, &face);
            self.battery_face = Printed::new(tex, face.w);
        }
    }

    pub(super) fn refresh_system_status(&mut self) {
        let revision = SYSTEM_STATUS_REV.load(Ordering::Acquire);
        if self.last_system_status_rev == revision { return; }
        let status = SYSTEM_STATUS.lock().unwrap_or_else(|p| p.into_inner()).clone();
        self.last_system_status_rev = revision;
        let clock = self.settings.time_format.format_clock(&status.clock);
        if clock != self.clock_text {
            self.clock_text = clock;
            if !self.clock_text.is_empty() {
                let face = slot_ui::word_ink(&self.clock_text, slot_ui::footer_ink(self.footer_inked_dark));
                let tex = match self.clock_texture {
                    Some(tex) => { self.gpu.update_face(tex, &face); tex }
                    None => { let tex = self.gpu.create_face(&face);
                        self.clock_texture = Some(tex); tex }
                };
                self.clock_face = Printed::new(tex, face.w);
            }
        }
        self.battery = status.battery;
        self.date_text = status.date;
        let percent = self.battery.map(|b| b.percent);
        let low = slot_ui::battery_low(self.battery, slot_ui::LOW_PERCENT);
        if percent != self.battery_percent || low != self.battery_low_shown {
            self.battery_percent = percent;
            self.battery_low_shown = low;
            // Just as with original Slot, the About label reflects the live
            // battery without rebuilding it on every animation frame.
            if let Some(tex) = self.about_texture {
                // The same sticker as prepare_about: the KONKR's own, or the
                // handheld's (it went back to the KONKR's on every battery
                // step, Siham 2026-11-15).
                let sticker = about_sticker(&StickerFields {
                    battery: percent, serial: "0000130", dirty_digit: '0',
                });
                self.gpu.update_face(tex, &sticker);
            }
            if let Some(percent) = percent {
                let face = slot_ui::word_ink(&format!("{percent}%"),
                    self.battery_ink(slot_ui::footer_ink(self.footer_inked_dark)));
                let tex = match self.battery_texture {
                    Some(tex) => { self.gpu.update_face(tex, &face); tex }
                    None => { let tex = self.gpu.create_face(&face);
                        self.battery_texture = Some(tex); tex }
                };
                self.battery_face = Printed::new(tex, face.w);
            } else { self.battery_face = Printed::default(); }
        }
    }

    /// The battery percent's ink: red while it is low (#87).
    pub(super) fn battery_ink(&self, ink: [u8; 3]) -> [u8; 3] {
        if slot_ui::battery_low(self.battery, slot_ui::LOW_PERCENT) { slot_ui::LOW_RED } else { ink }
    }

    /// Over the game, under 10 % and not charging: a small red battery in
    /// the top right corner, a second on, a second off (#87).
    pub(super) fn push_low_battery(&self, out: &mut Vec<Draw>) {
        if !slot_ui::battery_low(self.battery, slot_ui::VERY_LOW_PERCENT) { return; }
        if (self.born.elapsed().as_millis() / 1000) % 2 == 1 { return; }
        out.push(Draw::Tex {
            x: out_w() as f32 - 12.0 - slot_ui::BADGE_W, y: 10.0,
            w: slot_ui::BADGE_W, h: slot_ui::BADGE_H, tex: self.low_battery_badge, alpha: 1.0,
        });
    }

    /// COPYING n% on Library's slot. folder row, redrawn as it moves.
    /// Moves the carts' grey toward the card's state: 0.3 s each way.
    pub(super) fn advance_missing(&mut self) -> f32 {
        let target = if ROMS_MISSING.load(Ordering::Acquire) { 1.0 } else { 0.0 };
        let dt = self.missing_at.elapsed().as_secs_f32().min(0.1);
        self.missing_at = Instant::now();
        let step = dt / MISSING_FADE_S;
        self.missing_mix = if self.missing_mix < target { (self.missing_mix + step).min(target) }
            else { (self.missing_mix - step).max(target) };
        self.missing_mix
    }

    pub(super) fn refresh_slot_copy_face(&mut self) {
        let percent = SLOT_FOLDER_COPY.load(Ordering::Acquire);
        if percent == self.slot_copy_shown { return; }
        self.slot_copy_shown = percent;
        if percent < 0 { return; }
        // "COPYING n%", or just "n%" where it would reach the row's own
        // label (a square screen like the Pocket Classic's, beta38).
        let long = quick_value_face(&if percent == 101 { "PREPARING".to_owned() }
            else if percent == 100 { "FINALIZING".to_owned() }
            else { format!("COPYING {percent}%") }, true);
        let label = self.menu_textures[LIBRARY_ROWS[LIBRARY_SLOT_ROW]].1 as f32 * 0.79;
        let room = out_w() as f32 - 34.0 - 37.0 - label - 24.0;
        let face = if long.w as f32 * 0.79 <= room { long }
            else { quick_value_face(&if percent == 101 { "PREP…".to_owned() }
                else if percent == 100 { "FINISHING".to_owned() }
                else { format!("{percent}%") }, true) };
        self.gpu.update_face(self.slot_copy_face.0, &face);
        self.slot_copy_face = (self.slot_copy_face.0, face.w, face.h);
    }
}
