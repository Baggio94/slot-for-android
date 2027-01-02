//! RG Rotate's lid: the cover over the shelf and the game, its clock,
//! battery and dial.
use super::*;

impl Engine {
    /// push_hold_scene, as this frame's whole picture.
    pub(super) fn draw_hold_scene(&mut self) {
        let mut commands = Vec::new();
        self.push_hold_scene(&mut commands);
        self.gpu.fit(self.size);
        self.gpu.begin_frame();
        self.gpu.draw_list(&commands);
        self.gpu.end_frame(self.size);
    }

    /// The CRT-off / black-hold picture: dark slot, seated cartridge.
    pub(super) fn push_hold_scene(&self, commands: &mut Vec<Draw>) {
        if self.frontend_dark() || self.answered_dark() {
            commands.push(black_screen());
            if self.exiting_screen && !self.frontend.swapping() { commands.push(Draw::Game); }
            return;
        }
        commands.push(Draw::Rect {
            x: 0.0, y: 0.0, w: out_w() as f32, h: OUT_H as f32,
            // The shelf's own ground: black in OLED, as the shelf after it;
            // with Wallpaper None the theme's colour, as the shelf (Siham
            // 2026-11-14: no dark flash on insert/eject in Light/Original).
            colour: if self.wallpaper_none() {
                menu_style::shelf_ground()
            } else { menu_style::page_ground([0.085, 0.085, 0.093, 1.0]) },
        });
        // A wallpaper stays under the cart as on the shelf, tinted the same:
        // no dark screen before it on insert or eject (Siham 2026-11-18).
        if let Some((tex, tint, _)) = self.active_wallpaper() {
            slot_ui::draw_ground_tinted(Some(tex), tint, commands);
        }
        // A frontend's game: its cart alone, none before it is found. The one
        // it takes the place of stays until then: the cart and its slot went
        // out for a frame between the two.
        let alone = self.frontend_hides_shelf();
        if alone && !self.inserted && self.progress == 0.0
            && !self.frontend.cart_out() && !self.frontend.swapping() { return; }
        if let Some(shelf) = self.shelves.get(self.active) {
            if let Some(cart) = shelf.carts.get(shelf.index) {
                let (rest, scale) = shelf.selected_at();
                // Match upstream slot. v1.7: neighbours move out/fade in sync with
                // the 450ms seat animation and return on reverse ejection.
                if !alone { shelf.draw_row(Some(cart.stem.as_str()), 0.0, self.progress, 1.0, commands); }
                SlotChrome {
                    cart, face: shelf.shown(shelf.index), rest, scale,
                    seat: self.progress, alert: None, dim: 0.0,
                    screen: self.screen_power, game: true, over: false,
                    slot_faces: pick_slot_faces(self.slot_faces, self.home_slot_faces, Some(cart)),
                }.draw_with_cast_shadow(commands,self.clear_layers().0,self.clear_layers().1,
                    pick_closer(self.slot_faces, self.home_closers, Some(cart)),
                    !self.inserted && self.progress > 0.0, shelf.cast_shadow(shelf.index));
            } else {
                commands.push(Draw::Game);
            }
        }
    }

    /// The closed Rotate's shelf on a cart at random (its own shelf).
    pub(super) fn lid_random_cart(&mut self) {
        let Some(shelf) = self.shelves.get_mut(self.active) else { return };
        let n = shelf.carts.len();
        if n < 2 { return; }
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos() as usize ^ d.as_secs() as usize);
        let mut next = seed % n;
        if next == shelf.index { next = (next + 1) % n; }
        shelf.select(next);
    }

    /// The closed Rotate's shelf on the last cart played, on its system's
    /// shelf (Recents keeps the order; the cart is found by its ROM).
    pub(super) fn lid_last_played(&mut self) {
        let Some(root) = Self::recents_root() else { return };
        let Some(uri) = crate::recents::load(&root).into_iter().next() else { return };
        for (rack, shelf) in self.shelves.iter_mut().enumerate() {
            if rack >= RECENTS_RACK { break; }
            if let Some(i) = shelf.carts.iter().position(|c|
                crate::favorites::holds(std::slice::from_ref(&uri), c.rom.to_string_lossy().as_ref())) {
                self.active = rack;
                shelf.select(i);
                return;
            }
        }
    }

    /// The clock and percentage faces, finer, in `dark` or white ink.
    pub(super) fn refresh_lid_faces(&mut self, dark: bool) {
        let percent = self.battery.map(|b| format!("{}%", b.percent.min(100))).unwrap_or_default();
        let texts = [self.clock_text.clone(), percent];
        for (slot, text) in self.lid_faces.iter_mut().zip(texts) {
            if slot.0 == text && slot.1 == dark && slot.2.is_some() { continue; }
            if text.is_empty() { *slot = (text, dark, slot.2, 0); continue; }
            let face = slot_ui::word_ink_scaled(&text, slot_ui::footer_ink(dark), 3);
            let tex = match slot.2 {
                Some(tex) => { self.gpu.update_face(tex, &face); tex }
                None => self.gpu.create_face(&face),
            };
            *slot = (text.clone(), dark, Some(tex), slot_ui::word_width(&text));
        }
    }

    /// The closed Rotate's clock and battery, grown from their corners
    /// on the top line as the lid closes (`t` 0..1).
    pub(super) fn push_lid_status(&mut self, dark: bool, alpha: f32, commands: &mut Vec<Draw>) {
        self.refresh_lid_faces(dark);
        let printed = |f: &(String, bool, Option<slot_gfx::TexId>, u32)|
            f.2.filter(|_| f.3 > 0).map_or(Printed::default(), |tex| Printed::new(tex, f.3));
        let (clock, percent) = (printed(&self.lid_faces[0]), printed(&self.lid_faces[1]));
        let bolt = Some(if dark { self.bolt_light_texture } else { self.bolt_texture });
        slot_ui::draw_status_clock_grown(true, 1.0 + self.lid_k(), self.battery, percent, bolt,
            clock, slot_ui::footer_ink(dark), alpha, commands);
    }

    /// One of `lid_clock_faces`, made again only when `key` changes.
    pub(super) fn lid_clock_face(&mut self, i: usize, key: &str, make: impl FnOnce() -> slot_ui::UndoFace)
        -> Option<(slot_gfx::TexId, f32, f32)> {
        if key.is_empty() { return None; }
        let slot = &mut self.lid_clock_faces[i];
        if slot.0 != key || slot.1.is_none() {
            let face = make();
            if face.w == 0 || face.h == 0 { return None; }
            let tex = match slot.1 {
                Some(tex) => { self.gpu.update_face(tex, &face); tex }
                None => self.gpu.create_face(&face),
            };
            *slot = (key.to_string(), Some(tex), face.w, face.h);
        }
        slot.1.map(|tex| (tex, slot.2 as f32, slot.3 as f32))
    }

    /// The closed Rotate's big time centred on `cx`, its middle at `y`,
    /// `scale` times the status bar's, then the date (`date`) and the
    /// battery under it.
    pub(super) fn push_lid_big_clock(&mut self, cx: f32, y: f32, scale: f32, date: bool, alpha: f32,
        commands: &mut Vec<Draw>) {
        let mut next = y;
        let clock = self.clock_text.clone();
        if let Some((tex, w, h)) = self.lid_clock_face(0, &clock,
            || slot_ui::word_ink_scaled(&clock, slot_ui::footer_ink(false), LID_CLOCK_FINE)) {
            let k = scale / LID_CLOCK_FINE as f32;
            let (w, h) = (w * k, h * k);
            commands.push(Draw::Tex { x: cx - w / 2.0, y: y - h / 2.0, w, h, tex, alpha });
            next = y + h / 2.0;
        }
        if date {
            let text = self.date_text.clone();
            if let Some((tex, w, h)) = self.lid_clock_face(1, &text,
                || slot_ui::word_ink_scaled(&text, slot_ui::footer_ink(false), 3)) {
                let k = LID_DATE_SCALE / 3.0;
                let (w, h) = (w * k, h * k);
                commands.push(Draw::Tex { x: cx - w / 2.0, y: next, w, h, tex, alpha: alpha * 0.8 });
                next += h + 4.0;
            }
        }
        self.push_lid_battery(cx, next + 6.0, alpha, commands);
    }

    /// The battery as the status bar draws it, larger, centred on `cx`
    /// below `top`.
    pub(super) fn push_lid_battery(&mut self, cx: f32, top: f32, alpha: f32, commands: &mut Vec<Draw>) {
        self.refresh_lid_faces(false);
        let f = &self.lid_faces[1];
        let percent = f.2.filter(|_| f.3 > 0).map_or(Printed::default(), |tex| Printed::new(tex, f.3));
        let width = slot_ui::status_gauge_width(self.battery, percent);
        let mut parts = Vec::new();
        slot_ui::draw_status_gauge(cx + width / 2.0, top, self.battery, percent,
            Some(self.bolt_texture), [1.0, 1.0, 1.0, 1.0], &mut parts);
        commands.extend(parts.into_iter().map(|d| lid_place(d, cx, top, LID_BATTERY_SCALE, 0.0, alpha)));
    }

    /// Analog Clock: the dial in the middle, the date and battery below.
    pub(super) fn push_lid_dial(&mut self, cx: f32, alpha: f32, commands: &mut Vec<Draw>) {
        let size = LID_DIAL_SIZE;
        let top = LID_DIAL_TOP;
        if let Some((h, m)) = slot_ui::clock_hours_minutes(&self.clock_text) {
            let px = (size * panel_size().1 as f32 / OUT_H as f32).round().max(16.0) as u32;
            let key = format!("{h:02}:{m:02}/{px}");
            if let Some((tex, _, _)) = self.lid_clock_face(2, &key,
                || slot_ui::analog_clock_face(px, h, m, slot_ui::footer_ink(false))) {
                commands.push(Draw::Tex { x: cx - size / 2.0, y: top, w: size, h: size, tex, alpha });
            }
        }
        let mut next = top + size + 14.0;
        let text = self.date_text.clone();
        if let Some((tex, w, h)) = self.lid_clock_face(1, &text,
            || slot_ui::word_ink_scaled(&text, slot_ui::footer_ink(false), 3)) {
            let k = LID_DATE_SCALE / 3.0;
            let (w, h) = (w * k, h * k);
            commands.push(Draw::Tex { x: cx - w / 2.0, y: next, w, h, tex, alpha: alpha * 0.8 });
            next += h;
        }
        self.push_lid_battery(cx, next + 6.0, alpha, commands);
    }

    /// Game Info (Settings > Handheld > Game Info): NOW PLAYING at `top`, then
    /// the title and the system / time, under it or from `below` (Full
    /// Cart's, under the cart). Nothing when Off.
    pub(super) fn push_game_info(&mut self, cx: f32, top: f32, below: Option<f32>, alpha: f32,
                      commands: &mut Vec<Draw>) {
        let info = self.settings.rotate_game_info.min(3);
        if info == 0 || alpha <= 0.0 { return; }
        let (title, time) = (info & 1 != 0, info & 2 != 0);
        let width = out_w() as f32;
        // At `scale` of the menus' 30 px face, centred, cut with a fade if
        // too wide for the screen.
        let line = |engine: &mut Self, slot: usize, text: String, y: f32, scale: f32,
                        lit: bool, a: f32, commands: &mut Vec<Draw>| -> f32 {
            let key = format!("{text}/{lit}");
            if slot == 4 && engine.lid_clock_faces[slot].0 != key {
                engine.lid_title_started = None;
            }
            let Some((tex, w, h)) = engine.lid_clock_face(slot, &key,
                || slot_ui::quick_value_face_within(&text, lit, 1400)) else { return 0.0 };
            let travel = slot_ui::words_travel(w, scale, width - 48.0);
            let (w, h) = (w * scale, h * scale);
            if travel <= 0.0 {
                commands.push(Draw::Tex { x: cx - w / 2.0, y, w, h, tex, alpha: a });
            } else {
                let shift = if slot == 4 && engine.lid_covered && a >= 1.0 {
                    let since = engine.lid_title_started.get_or_insert_with(Instant::now);
                    finite_title_scroll(travel, since.elapsed().as_secs_f32()).0
                } else { 0.0 };
                commands.push(Draw::Span(Some(slot_gfx::Span {
                    left: 24.0, right: width - 24.0,
                    feather_left: shift.clamp(0.01, 24.0),
                    feather_right: (travel - shift).clamp(0.01, 24.0) })));
                commands.push(Draw::Tex { x: 24.0 - slot_ui::MENU_PAD as f32 * scale - shift, y, w, h, tex, alpha: a });
                commands.push(Draw::Span(None));
            }
            h
        };
        line(self, 3, "NOW PLAYING".into(), top, 0.62, false, alpha * 0.85, commands);
        let mut y = below.unwrap_or(top + 34.0);
        let cart_title = self.shelves.get(self.active).and_then(|s| s.carts.get(s.index))
            .map(slot_ui::label_text).unwrap_or_default();
        let system = self.current_cart_platform().name().to_string();
        let played = played_text(self.play_time);
        if title && !cart_title.is_empty() {
            y += line(self, 4, cart_title, y, 0.78, true, alpha, commands) + 2.0;
        }
        let rest = match (title, time) {
            (true, true) => format!("{system}  \u{b7}  {played}"),
            (true, false) => system,
            _ => played,
        };
        let scale = if title { 0.52 } else { 0.7 };
        line(self, 5, rest, y, scale, !title, alpha * if title { 0.8 } else { 0.9 }, commands);
    }

    /// The closed Rotate in a game (Settings > Interface > RG Rotate > In
    /// Game): the screen switches off like a CRT, then the cover comes in.
    /// How far the lid's animation is, eased: it starts and ends softly,
    /// as the screen's own turn does (beta42).
    pub(super) fn lid_k(&self) -> f32 {
        let t = self.lid_t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    pub(super) fn draw_lid_game(&mut self) {
        let t = self.lid_k();
        let mode = self.settings.rotate_game_cover;
        let mut commands = Vec::new();
        if mode == 2 {
            // The game's last frame, dimmed.
            self.gpu.set_screen_power(1.0);
            commands.push(Draw::Game);
            commands.push(Draw::Rect { x: 0.0, y: 0.0, w: out_w() as f32, h: OUT_H as f32,
                colour: [0.0, 0.0, 0.0, 0.62 * t] });
            self.push_lid_status(false, t, &mut commands);
        } else {
            let screen = (1.0 - t * 2.0).clamp(0.0, 1.0);
            let cover = ((t - 0.5) * 2.0).clamp(0.0, 1.0);
            // First half: the game's screen switching off, alone. The cover
            // drawn over it hid it under black (beta42: the first 225 ms
            // were a black screen, then the cover all at once).
            if screen > 0.0 {
                self.gpu.set_screen_power(screen);
                commands.push(Draw::Game);
                self.gpu.fit(self.size);
                self.gpu.begin_frame();
                self.gpu.draw_list(&commands);
                self.gpu.end_frame(self.size);
                return;
            }
            let mut scene = Vec::new();
            if mode == 0 {
                self.push_lid_scene(&mut scene);
            } else {
                scene.push(Draw::Rect { x: 0.0, y: 0.0, w: out_w() as f32, h: OUT_H as f32,
                    colour: menu_style::page_ground([0.085, 0.085, 0.093, 1.0]) });
                if let Some(shelf) = self.shelves.get(self.active) {
                    shelf.draw_selected_centred(out_w() as f32 / 2.0, OUT_H as f32 * 0.55,
                        out_w() as f32 * 0.62, OUT_H as f32 * 0.56, 1.0, 1.0, &mut scene);
                }
            }
            // Full Cart settles in, a touch closer as it comes. Inserted
            // Cart keeps its size: shrunk, it pulled the part of the seated
            // cart below the screen's edge into view, label and all
            // (Siham 2026-11-14).
            let k = if mode == 0 { 1.0 } else { 0.94 + 0.06 * cover };
            let (cx, cy) = (out_w() as f32 / 2.0, OUT_H as f32 / 2.0);
            // Drawn whole, then faded from the switched-off screen's black:
            // fading each layer let the cart show through the slot's front,
            // label and all (Siham 2026-11-14).
            commands.extend(scene.into_iter().map(|d| lid_place(d, cx, cy, k, 0.0, 1.0)));
            if cover < 1.0 {
                commands.push(Draw::Rect { x: 0.0, y: 0.0, w: out_w() as f32, h: OUT_H as f32,
                    colour: [0.0, 0.0, 0.0, 1.0 - cover] });
            }
            if mode == 0 {
                // The cart sits low in its slot: the time and battery take
                // the free band above it, large, as in the first Rotate
                // betas (Siham 2026-11-14), and leave the corners empty.
                self.push_lid_big_clock(cx, LID_INSERTED_CLOCK_Y, LID_INSERTED_CLOCK_SCALE,
                    false, cover, &mut commands);
                // Game Info above the slot: NOW PLAYING, the title, then the
                // system and time on one line.
                self.push_game_info(cx, OUT_H as f32 - MOUTH_H - 132.0, None, cover, &mut commands);
            } else {
                self.push_lid_status(false, cover, &mut commands);
                // Full Cart: NOW PLAYING over the cart, the title, system
                // and time under it, like a music player's (Siham 2026-11-15).
                let cart = self.shelves.get(self.active).and_then(|shelf| shelf.selected_centred_box(
                    out_w() as f32 / 2.0, OUT_H as f32 * 0.55, out_w() as f32 * 0.62, OUT_H as f32 * 0.56));
                if let Some((_, y, _, h)) = cart {
                    // As lid_place puts it: k times as far from the middle.
                    let (top, bottom) = (cy + (y - cy) * k, cy + (y + h - cy) * k);
                    self.push_game_info(cx, top - 36.0, Some(bottom + 14.0), cover, &mut commands);
                }
            }
        }
        self.gpu.fit(self.size);
        self.gpu.begin_frame();
        self.gpu.draw_list(&commands);
        self.gpu.end_frame(self.size);
    }

    /// The closed Rotate with no game, over the shelf already drawn: the
    /// shelf steps back from the top line (Drifting Shelf), or the cover
    /// rises over it (Last Played, Random Cart), or the screen goes dark.
    /// `row`: the shelf's carts in `commands`, all Drifting Shelf shrinks
    /// (the slot bar keeps its size, Siham 2026-11-14).
    pub(super) fn push_lid_shelf(&mut self, commands: &mut Vec<Draw>, row: std::ops::Range<usize>) {
        let t = self.lid_k();
        match self.settings.rotate_shelf_cover {
            0 => {
                // Shrunk from its foot, the shelf leaves the top line free.
                let k = 1.0 - 0.12 * t;
                let (cx, cy) = (out_w() as f32 / 2.0, OUT_H as f32);
                // Only the carts: the wallpaper and the slot bar stay put.
                let end = row.end.min(commands.len());
                for draw in &mut commands[row.start.min(end)..end] {
                    *draw = lid_place(*draw, cx, cy, k, 0.0, 1.0);
                }
            }
            mode @ (4 | 5) => {
                // Digital Clock, Analog Clock: the theme's ground, a big
                // time or a dial, the date and the battery.
                let g = menu_style::page_ground([0.085, 0.085, 0.093, 1.0]);
                commands.push(Draw::Rect { x: 0.0, y: 0.0, w: out_w() as f32, h: OUT_H as f32,
                    colour: [g[0], g[1], g[2], t] });
                let cx = out_w() as f32 / 2.0;
                if mode == 4 {
                    self.push_lid_big_clock(cx, LID_DIGITAL_CLOCK_Y, LID_DIGITAL_CLOCK_SCALE,
                        true, t, commands);
                } else {
                    self.push_lid_dial(cx, t, commands);
                }
            }
            mode => {
                commands.push(Draw::Rect { x: 0.0, y: 0.0, w: out_w() as f32, h: OUT_H as f32,
                    colour: if mode == 3 { [0.0, 0.0, 0.0, t] }
                        else { let g = menu_style::page_ground([0.085, 0.085, 0.093, 1.0]);
                               // Opaque once closed: no shelf or slot bar
                               // ghosting through (Siham 2026-11-15).
                               [g[0], g[1], g[2], t] } });
                if mode != 3 {
                    if let Some(shelf) = self.shelves.get(self.active) {
                        // The shelf's own cart lifts to the middle.
                        shelf.draw_selected_centred(out_w() as f32 / 2.0, OUT_H as f32 * 0.55,
                            out_w() as f32 * 0.62, OUT_H as f32 * 0.56, t,
                            (t * 4.0).min(1.0), commands);
                    }
                }
            }
        }
    }

    /// The closed RG Rotate during a game: the hold scene's cartridge,
    /// seated, in front of a switched-off screen.
    pub(super) fn push_lid_scene(&self, commands: &mut Vec<Draw>) {
        commands.push(Draw::Rect {
            x: 0.0, y: 0.0, w: out_w() as f32, h: OUT_H as f32,
            colour: menu_style::page_ground([0.085, 0.085, 0.093, 1.0]),
        });
        let Some(shelf) = self.shelves.get(self.active) else { return };
        let Some(cart) = shelf.carts.get(shelf.index) else { return };
        let (rest, scale) = shelf.selected_at();
        shelf.draw_row(Some(cart.stem.as_str()), 0.0, 1.0, 1.0, commands);
        let start = commands.len();
        SlotChrome {
            cart, face: shelf.shown(shelf.index), rest, scale,
            seat: 1.0, alert: None, dim: 0.0,
            screen: 0.0, game: true, over: false,
            slot_faces: pick_slot_faces(self.slot_faces, self.home_slot_faces, Some(cart)),
        }.draw_with_cast_shadow(commands, self.clear_layers().0, self.clear_layers().1,
            pick_closer(self.slot_faces, self.home_closers, Some(cart)), false, shelf.cast_shadow(shelf.index));
        // The clock and Game Info are above the slot.
        slot_ui::melt_above_bar(cart, 1.0, commands, start);
    }
}
