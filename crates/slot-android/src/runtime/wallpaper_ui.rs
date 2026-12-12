//! Wallpapers on the shelf: the general one, each shelf's own, the
//! mosaic, and the wallpaper rows of Settings > General.
use super::*;

impl Engine {
    /// Upstream Slot v1.13 decodes shelf wallpapers on a worker after boot so
    /// L1/R1 never waits on a PNG. The current shelf is decoded first. Only
    /// the shelves with a wallpaper of their own get a texture: the others
    /// draw General's, and None draws the theme's ground.
    pub(super) fn reload_shelf_wallpapers(&mut self, root: Option<&Path>) {
        use crate::settings::WallpaperPick;
        let count = self.shelves.len();
        self.shelf_wallpaper_texs.resize(count, None);
        self.shelf_wallpaper_ready.resize(count, false);
        self.shelf_wallpaper_luma.resize(count, None);
        self.shelf_wallpaper_personal.resize(count, false);
        self.shelf_wallpaper_rx = None;
        let mut order: Vec<usize> = (0..count).collect();
        order.sort_by_key(|i| *i != self.active);
        // A shelf's own wallpaper, and General's Default: each shelf has its
        // own mosaic. Each with the look it shows (Blur, Halo).
        let jobs: Vec<(usize, WallpaperPick, crate::settings::WallpaperLook)> = order.into_iter()
            .filter_map(|i| self.effective_shelf_wallpaper(i).cloned()
                .or_else(|| self.settings.wallpaper.is_mosaic().then(|| self.settings.wallpaper.clone()))
                .map(|pick| (i, pick, self.settings.look_on(i))))
            .filter(|(_, pick, _)| matches!(pick, WallpaperPick::Default | WallpaperPick::Blur
                | WallpaperPick::Halo | WallpaperPick::Slot | WallpaperPick::SlotBlur | WallpaperPick::File(_)))
            .collect();
        // A shelf being remade keeps its wallpaper until the new one is
        // ready (no flash of General's while Blur or Halo change); the
        // others show General's.
        for shelf in 0..count {
            if !jobs.iter().any(|(i, _, _)| *i == shelf) {
                self.shelf_wallpaper_ready[shelf] = false;
                self.shelf_wallpaper_luma[shelf] = None;
                self.shelf_wallpaper_personal[shelf] = false;
            }
        }
        if jobs.is_empty() { return; }
        let root = root.map(Path::to_path_buf);
        let theme = self.settings.appearance.def();
        // Only a few native-sized RGBA images may wait for the GL uploader.
        // The producer alone waits; the GL thread still polls without blocking.
        let (tx, rx) = std::sync::mpsc::sync_channel(3);
        let spawned = std::thread::Builder::new().name("slot-wallpaper".into()).spawn(move || {
            for (index, pick, look) in jobs {
                let (rgba, personal) = shelf_wallpaper_pixels(root.as_deref(), &pick, look, index, theme);
                // A missing or unreadable image: the shelf shows General's.
                let Some(rgba) = rgba else {
                    if tx.send((index, Vec::new(), 0.0, false)).is_err() { return; }
                    continue
                };
                let luma = slot_ui::top_line_luma(&rgba, slot_ui::native_w());
                if tx.send((index, rgba, luma, personal)).is_err() { return; }
            }
        });
        match spawned {
            Ok(_) => self.shelf_wallpaper_rx = Some(rx),
            Err(error) => crate::log_warn(&format!("shelf wallpaper worker failed: {error}")),
        }
    }

    /// Upload at most one decoded shelf wallpaper per frame.
    pub(super) fn poll_shelf_wallpapers(&mut self) {
        let Some(rx) = self.shelf_wallpaper_rx.as_ref() else { return };
        let (index, rgba, luma, personal) = match rx.try_recv() {
            Ok(made) => made,
            // Every shelf done: nothing more to wait for.
            Err(std::sync::mpsc::TryRecvError::Disconnected) => { self.shelf_wallpaper_rx = None; return; }
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
        };
        if rgba.is_empty() {
            // Its image is gone: General's shows.
            if let Some(ready) = self.shelf_wallpaper_ready.get_mut(index) { *ready = false; }
            return;
        }
        crate::frame_watch::did(crate::frame_watch::WORK_WALLPAPER);
        let Some(slot) = self.shelf_wallpaper_texs.get_mut(index) else { return };
        // The size General's wallpaper is made at (reload_wallpaper).
        let (w, h) = (slot_ui::native_w(), slot_ui::native_h());
        *slot = Some(if let Some(tex) = *slot {
            self.gpu.update_texture(tex, w, h, &rgba);
            tex
        } else {
            self.gpu.create_texture(w, h, &rgba)
        });
        if let Some(tex) = *slot { self.gpu.pack_static_recovery(tex); }
        self.shelf_wallpaper_ready[index] = true;
        if let Some(slot) = self.shelf_wallpaper_luma.get_mut(index) { *slot = Some(luma); }
        if let Some(slot) = self.shelf_wallpaper_personal.get_mut(index) { *slot = personal; }
    }

    /// The wallpaper the shelf on screen shows: its own once decoded (its
    /// own pick, or its mosaic for General's Default), else General's; with
    /// how much its Tint shades it (an image only) and its top line's
    /// luma. None for Wallpaper None, the theme's ground.
    pub(super) fn effective_shelf_wallpaper(&self,rack:usize)->Option<&crate::settings::WallpaperPick> {
        if let Some(slot)=rack.checked_sub(COLLECTION_BASE) {
            self.organization.collection(slot).and_then(|c|c.wallpaper.as_ref())
        } else {self.settings.shelf_wallpaper(rack)}
    }

    /// A collection without a wallpaper of its own while General shows
    /// the shelves' mosaics: no mosaic is a collection's, so it shows the
    /// theme's plain colour, as Wallpaper None does (Siham 2026-12-05). It
    /// showed whichever system's mosaic General had last made.
    pub(super) fn collection_plain(&self, rack: usize) -> bool {
        rack >= COLLECTION_BASE && self.effective_shelf_wallpaper(rack).is_none()
            && (self.settings.wallpaper.is_mosaic() || self.settings.wallpaper == crate::settings::WallpaperPick::Shelf)
    }

    pub(super) fn active_wallpaper(&self) -> Option<(slot_gfx::TexId, f32, Option<f32>)> {
        use crate::settings::WallpaperPick;
        let shelf = self.active;
        if self.collection_plain(shelf) { return None; }
        if *self.effective_shelf_wallpaper(shelf).unwrap_or(&self.settings.wallpaper) == WallpaperPick::None { return None; }
        if (self.effective_shelf_wallpaper(shelf).is_some() || self.settings.wallpaper.is_mosaic())
            && self.shelf_wallpaper_ready.get(shelf).copied().unwrap_or(false) {
            if let Some(tex) = self.shelf_wallpaper_texs.get(shelf).copied().flatten() {
                let personal = self.shelf_wallpaper_personal.get(shelf).copied().unwrap_or(false);
                let darken = if personal { self.settings.look_on(shelf).darken_alpha() } else { 0.0 };
                return Some((tex, darken, self.shelf_wallpaper_luma.get(shelf).copied().flatten()));
            }
        }
        if self.settings.wallpaper == WallpaperPick::None { return None; }
        let darken = if self.wallpaper_personal { self.settings.wallpaper_look.darken_alpha() } else { 0.0 };
        self.wallpaper_texture.map(|tex| (tex, darken, self.wallpaper_top_luma))
    }

    /// The shelf on screen shows Wallpaper None: the theme's own colour.
    pub(super) fn wallpaper_none(&self) -> bool {
        self.collection_plain(self.active)
            || *self.effective_shelf_wallpaper(self.active).unwrap_or(&self.settings.wallpaper) == crate::settings::WallpaperPick::None
    }

    /// Whether Delete Wallpaper has a file to remove: the edited shelf's own
    /// Wallpapers/<shelf>.png, user.png for General.
    pub(super) fn removable_wallpaper(&self) -> bool {
        if let Some(collection) = self.edited_collection() {
            // Its own imported picture, while it shows it.
            let file = crate::wallpaper::collection_file(&collection.name);
            return collection.wallpaper == Some(crate::settings::WallpaperPick::File(file.clone()))
                && Self::recents_root().is_some_and(|root| root.join("Wallpapers").join(&file).is_file());
        }
        match self.wallpaper_edit {
            Some(shelf) => Self::recents_root().is_some_and(|root|
                crate::wallpaper::for_shelf(&root, shelf).is_some()),
            None => self.custom_wallpaper_present,
        }
    }

    pub(super) fn set_wallpaper_target(&self) {
        let target = match self.edited_collection() {
            Some(collection) => Some(crate::wallpaper::collection_file(&collection.name)),
            None => self.wallpaper_edit.and_then(crate::wallpaper::shelf_target),
        };
        *WALLPAPER_TARGET.lock().unwrap_or_else(|e| e.into_inner()) = target;
    }

    /// General's wallpaper, made on a worker (a Blur takes a moment): the
    /// one on screen stays until it is ready. In tests, at once.
    pub(super) fn reload_wallpaper(&mut self, root: Option<&Path>) {
        let (pick, look) = (self.settings.wallpaper.clone(), self.settings.wallpaper_look);
        let (shelf, theme) = (Some(self.active), self.settings.appearance.def());
        self.wallpaper_rx = None;
        if cfg!(test) {
            let made = wallpaper_pixels(root, &pick, look, shelf, theme);
            self.take_wallpaper(made);
        } else {
            let owned = root.map(Path::to_path_buf);
            let (tx, rx) = std::sync::mpsc::channel();
            let spawned = std::thread::Builder::new().name("slot-wallpaper-general".into())
                .spawn(move || { let _ = tx.send(wallpaper_pixels(owned.as_deref(), &pick, look, shelf, theme)); });
            match spawned {
                Ok(_) => self.wallpaper_rx = Some(rx),
                Err(error) => {
                    crate::log_warn(&format!("wallpaper worker failed: {error}"));
                    let made = wallpaper_pixels(root, &self.settings.wallpaper,
                        self.settings.wallpaper_look, shelf, theme);
                    self.take_wallpaper(made);
                }
            }
        }
        self.reload_shelf_wallpapers(root);
    }

    /// General's new wallpaper, once made; true when it was uploaded.
    pub(super) fn poll_wallpaper(&mut self) -> bool {
        let Some(made) = self.wallpaper_rx.as_ref().and_then(|rx| rx.try_recv().ok()) else { return false };
        self.wallpaper_rx = None;
        crate::frame_watch::did(crate::frame_watch::WORK_WALLPAPER);
        self.take_wallpaper(made);
        true
    }

    pub(super) fn take_wallpaper(&mut self, (image, personal): (Option<Vec<u8>>, bool)) {
        self.wallpaper_personal = personal;
        if let Some(rgba) = image.as_deref() {
            self.wallpaper_top_luma = Some(slot_ui::top_line_luma(rgba, slot_ui::native_w()));
        }
        if let Some(rgba) = image {
            self.wallpaper_texture = Some(if let Some(tex) = self.wallpaper_texture {
                self.gpu.update_texture(tex, slot_ui::native_w(), slot_ui::native_h(), &rgba);
                tex
            } else {
                self.gpu.create_texture(slot_ui::native_w(), slot_ui::native_h(), &rgba)
            });
            if let Some(tex) = self.wallpaper_texture { self.gpu.pack_static_recovery(tex); }
        }
        // None deliberately leaves the texture allocated for quick reactivation
        // but never draws it, avoiding repeated GL allocations on toggling.
    }

    pub(super) fn refresh_wallpaper_name(&mut self) {
        let crate::settings::WallpaperPick::File(_) = &self.settings.wallpaper
            else { return };
        let name = self.settings.wallpaper.label();
        let short: String = name.chars().take(18).collect();
        let face = quick_value_face(&short, true);
        self.wallpaper_name_face = Some(
            if let Some((tex, _, _)) = self.wallpaper_name_face {
                self.gpu.update_face(tex, &face);
                (tex, face.w, face.h)
            } else {
                (self.gpu.create_face(&face), face.w, face.h)
            });
    }

    pub(super) fn cycle_wallpaper(&mut self, right: bool) {
        let root = PATHS.lock().unwrap_or_else(|e| e.into_inner())
            .as_ref().map(|(root,_)|root.clone());
        let Some(root) = root.as_deref() else { return };
        self.settings.wallpaper = self.settings.wallpaper.step(root, right);
        self.reload_wallpaper(Some(root));
        self.refresh_wallpaper_name();
        self.persist_settings();
    }

    /// The wallpaper the page's shelf shows (General's for General).
    pub(super) fn edited_wallpaper(&self) -> &crate::settings::WallpaperPick {
        match self.wallpaper_edit {
            Some(shelf) if shelf >= COLLECTION_BASE =>
                self.edited_own_wallpaper().unwrap_or(&self.settings.wallpaper),
            Some(shelf) => self.settings.wallpaper_on(shelf),
            None => &self.settings.wallpaper,
        }
    }

    /// The look the page's shelf shows.
    pub(super) fn edited_look(&self) -> crate::settings::WallpaperLook {
        match self.wallpaper_edit {
            Some(shelf) => self.settings.look_on(shelf),
            None => self.settings.wallpaper_look,
        }
    }

    pub(super) fn wallpaper_look_idle(&self, row: usize) -> bool {
        use crate::settings::WallpaperPick;
        let pick = self.edited_wallpaper();
        self.wallpaper_edit.is_some_and(|shelf| self.settings.shelf_wallpaper(shelf).is_none())
            || (row == BLUR_ROW && *pick == WallpaperPick::None)
            || (row == DARKEN_ROW && !matches!(pick, WallpaperPick::File(_) | WallpaperPick::Random))
    }

    /// Interface > Wallpaper's six rows, whatever the wallpaper, and their
    /// values' keys: the third is Halo with Default, Tint otherwise, idle
    /// but for an image (Random deals images) (Siham 2026-11-19).
    pub(super) fn wallpaper_rows(&self) -> (Vec<usize>, Vec<usize>) {
        let (third, key) = if self.edited_wallpaper().is_mosaic() { (HALO_ROW, HALO_KEY) }
            else { (DARKEN_ROW, DARKEN_KEY) };
        (vec![133, 83, BLUR_ROW, third, 43, 45],
         vec![SHELF_PICK_KEY, WALLPAPER_PICK_KEY, BLUR_KEY, key, usize::MAX, usize::MAX])
    }

    /// Blur, Halo or Tint one step, on General or the page's shelf; a new
    /// Blur or Halo remakes the wallpapers it shows on.
    pub(super) fn cycle_wallpaper_look(&mut self, row: usize, right: bool) {
        use crate::settings::WallpaperLook;
        let mut look = self.edited_look();
        let value = match row { BLUR_ROW => &mut look.blur, HALO_ROW => &mut look.halo, _ => &mut look.darken };
        let next = WallpaperLook::step(*value, right);
        if next == *value { return; }
        *value = next;
        self.settings.set_look(self.wallpaper_edit, look);
        if row != DARKEN_ROW {
            let root = Self::recents_root();
            match self.wallpaper_edit {
                None => self.reload_wallpaper(root.as_deref()),
                Some(_) => self.reload_shelf_wallpapers(root.as_deref()),
            }
        }
        self.persist_settings();
    }

    /// Interface > Wallpaper > Shelf: General, then the shelves with carts
    /// (Recents while it is on, Favorites once a cart is in it), then every
    /// collection made, in Collections' order, its own row gone
    /// (Siham 2026-12-12).
    pub(super) fn cycle_wallpaper_shelf(&mut self, right: bool) {
        let n = crate::wallpaper::SHELF_KEYS.len().min(self.shelves.len());
        let mut choices: Vec<Option<usize>> = vec![None];
        choices.extend((0..n).filter(|&i| !self.shelves[i].carts.is_empty()
            && (i != RECENTS_RACK || self.settings.show_recents)).map(Some));
        choices.extend(self.organization.collections.iter()
            .filter(|c| c.slot < COLLECTION_COUNT).map(|c| Some(COLLECTION_BASE + c.slot)));
        let at = choices.iter().position(|c| *c == self.wallpaper_edit).unwrap_or(0);
        let m = choices.len();
        self.wallpaper_edit = choices[if right { (at + 1) % m } else { (at + m - 1) % m }];
        self.refresh_wallpaper_edit_face();
        self.refresh_collection_name_face();
    }

    /// The collection Interface > Wallpaper edits, if a collection.
    pub(super) fn edited_collection(&self) -> Option<&crate::organizer::Collection> {
        self.wallpaper_edit.and_then(|rack| rack.checked_sub(COLLECTION_BASE))
            .and_then(|slot| self.organization.collection(slot))
    }

    /// The edited shelf's own wallpaper (a system's or a collection's),
    /// None when it shows General's.
    pub(super) fn edited_own_wallpaper(&self) -> Option<&crate::settings::WallpaperPick> {
        let shelf = self.wallpaper_edit?;
        if shelf >= COLLECTION_BASE { self.edited_collection().and_then(|c| c.wallpaper.as_ref()) }
        else { self.settings.shelf_wallpaper(shelf) }
    }

    /// The edited collection's name, for Shelf's value.
    pub(super) fn refresh_collection_name_face(&mut self) {
        let Some(name) = self.edited_collection().map(|c| c.name.clone()) else { return };
        let short: String = name.chars().take(18).collect();
        let face = quick_value_face(&short, true);
        self.collection_name_face = Some(
            if let Some((tex, _, _)) = self.collection_name_face {
                self.gpu.update_face(tex, &face);
                (tex, face.w, face.h)
            } else {
                (self.gpu.create_face(&face), face.w, face.h)
            });
    }

    /// A collection's Wallpaper one step: General, None, slot., then the
    /// pictures in Wallpapers/, as its page offered them (beta16). Saved
    /// with the collection, as there.
    fn cycle_collection_wallpaper(&mut self, right: bool) {
        use crate::settings::WallpaperPick as W;
        if self.external_pending { return; }
        let Some(collection) = self.edited_collection() else { return };
        let id = collection.id.clone();
        let current = collection.wallpaper.clone();
        let files = Self::recents_root().map(|root| crate::wallpaper::list(&root)).unwrap_or_default();
        let mut choices: Vec<Option<W>> = vec![None, Some(W::None), Some(W::Slot)];
        choices.extend(files.into_iter().map(|file| Some(W::File(file))));
        let at = choices.iter().position(|c| *c == current).unwrap_or(0);
        let m = choices.len();
        let next = choices[if right { (at + 1) % m } else { (at + m - 1) % m }].clone();
        let mut command = serde_json::json!({"action": "wallpaper", "id": id});
        match next {
            None => command["mode"] = "general".into(),
            Some(W::None) => command["mode"] = "none".into(),
            Some(W::File(file)) => { command["mode"] = "file".into(); command["file"] = file.into(); }
            Some(_) => command["mode"] = "slot".into(),
        }
        self.open_organizer(serde_json::json!({"page": "native_edit", "command": command, "notice": ""}));
    }

    /// Interface > Wallpaper > Wallpaper: General's, or the edited shelf's
    /// own (GENERAL to show General's again).
    pub(super) fn cycle_edited_wallpaper(&mut self, right: bool) {
        let Some(shelf) = self.wallpaper_edit else {
            self.cycle_wallpaper(right);
            return;
        };
        if shelf >= COLLECTION_BASE {
            self.cycle_collection_wallpaper(right);
            return;
        }
        let Some(root) = Self::recents_root() else { return };
        let next = crate::settings::WallpaperPick::shelf_step(
            self.settings.shelf_wallpaper(shelf), &root, shelf, right);
        self.settings.set_shelf_wallpaper(shelf, next);
        self.reload_shelf_wallpapers(Some(&root));
        self.refresh_wallpaper_edit_face();
        self.persist_settings();
    }

    /// The edited shelf's image name, for Wallpaper's value.
    pub(super) fn refresh_wallpaper_edit_face(&mut self) {
        let Some(pick @ crate::settings::WallpaperPick::File(_)) = self.edited_own_wallpaper().cloned()
            else { return };
        let short: String = pick.label().chars().take(18).collect();
        let face = quick_value_face(&short, true);
        self.wallpaper_edit_face = Some(
            if let Some((tex, _, _)) = self.wallpaper_edit_face {
                self.gpu.update_face(tex, &face);
                (tex, face.w, face.h)
            } else {
                (self.gpu.create_face(&face), face.w, face.h)
            });
    }

    pub(super) fn cycle_wallpaper_row(&mut self, row: usize, right: bool, confirm: bool) {
        let Some(which)=self.wallpaper_rows().0.get(row).copied() else {return};
        match which {
            133 => self.cycle_wallpaper_shelf(right),
            83 => self.cycle_edited_wallpaper(right),
            BLUR_ROW | HALO_ROW | DARKEN_ROW if !confirm && !self.wallpaper_look_idle(which) =>
                self.cycle_wallpaper_look(which, right),
            43 if confirm => {
                self.wallpaper_import = self.wallpaper_edit;
                self.set_wallpaper_target();
                UI_ACTION.lock().unwrap_or_else(|e|e.into_inner()).push_back(8);
            }
            45 if confirm && self.removable_wallpaper() => {
                self.wallpaper_import = None;
                self.set_wallpaper_target();
                UI_ACTION.lock().unwrap_or_else(|e|e.into_inner()).push_back(10);
                // A collection's picture gone: it shows General's again.
                if let Some(id) = self.edited_collection().map(|c| c.id.clone()) {
                    self.open_organizer(serde_json::json!({"page": "native_edit", "notice": "",
                        "command": {"action": "wallpaper", "id": id, "mode": "general"}}));
                }
                if self.wallpaper_edit.is_none() {
                    self.custom_wallpaper_present=false;
                }
            }
            _ => {}
        }
    }
}
