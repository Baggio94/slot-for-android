//! Save States: the polaroids over a game.
use super::*;

impl Engine {
    /// Android removes the Polaroid's RetroArch copy too.
    pub(super) fn forget_polaroid(&self, core: &str, stamp: &str) {
        if let Some(uri) = self.requested_uri.as_deref() {
            let event = serde_json::json!({
                "uri": uri, "core": core, "deleted_stamp": stamp
            }).to_string();
            SAVE_SYNC.lock().unwrap_or_else(|e| e.into_inner()).push_back(event);
        }
    }

    pub(super) fn delete_selected_polaroid(&mut self) {
        let mut deleted=None;
        if let (Some(game),Some(p))=(self.game.as_mut(),self.polaroids.as_mut()) {
            if let Some(entry)=p.selected() {
                if let Err(err)=game.delete_manual(&entry.stamp) {
                    set_error_message("Couldn't delete this save state.", &err);
                    p.keep();
                } else {
                    deleted=Some((game.core_kind().as_str(), entry.stamp.clone()));
                    p.remove_selected();
                }
            }
        }
        if let Some((core,stamp))=deleted { self.forget_polaroid(core,&stamp); }
        if self.polaroids.as_ref().is_some_and(|p|p.is_empty()) {
            self.overlay=ShelfOverlay::None;
        } else {
            self.update_polaroid_title();
        }
    }

    pub(super) fn update_polaroid_title(&mut self) {
        let Some(p)=self.polaroids.as_mut() else {return;};
        let title=if p.confirming() { slot_ui::CONFIRM_TITLE.to_owned() }
            else { p.title(&stamp_now()) };
        let face=title_face(&title);
        let tex=match self.polaroid_title_texture {
            Some(tex)=>{
                self.gpu.update_face(tex, &face);
                tex
            }
            None=>{
                let tex=self.gpu.create_face(&face);
                self.polaroid_title_texture=Some(tex);
                tex
            }
        };
        p.set_title_face(Some(tex));
    }

    pub(super) fn open_polaroids(&mut self) {
        let Some(game)=self.game.as_ref() else {return;};
        let entries=game.history();
        if entries.is_empty() {
            set_message("No states yet. SELECT + R1 saves one.".into());
            return;
        }
        let mut polaroids=Polaroids::new(entries);
        let mut faces=Vec::new();
        for (index,entry) in polaroids.entries.iter().enumerate() {
            let face=photo_face(entry);
            let tex=if let Some(tex)=self.photo_textures.get(index).copied() {
                self.gpu.update_face(tex, &face);
                tex
            } else {
                let tex=self.gpu.create_face(&face);
                self.photo_textures.push(tex);
                tex
            };
            faces.push(tex);
        }
        polaroids.set_faces(faces);
        let hints=[("B","Back"),("Y","Delete"),("A","Load"),("X","Undo")];
        let hint_faces=hints.map(|(key,label)| {
            let face=hint_face(crate::controls::menu_keycap(key, self.controls.menu_swap_ab),label);
            self.gpu.create_face(&face)
        });
        polaroids.set_hint_faces(hint_faces.to_vec());
        let confirm_faces=slot_ui::CONFIRM_LEGEND.map(|(key,label)| {
            let face=hint_face(crate::controls::menu_keycap(key, self.controls.menu_swap_ab),label);
            self.gpu.create_face(&face)
        });
        polaroids.set_confirm_faces(confirm_faces.to_vec());
        if game.undo_available() {polaroids.set_undo(Some("undo"));}
        self.polaroids=Some(polaroids);
        self.update_polaroid_title();
        self.overlay=ShelfOverlay::States;
    }
}
