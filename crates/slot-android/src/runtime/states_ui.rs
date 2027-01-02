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

    /// A state's picture shows its game where it plays. A home console's took
    /// the place of the last handheld game played, at its shape.
    pub(super) fn place_state_picture(&mut self) {
        let area=self.gpu.game_rect().zip(self.game.as_ref()).map(|(rect,game)| game.state_picture_area(rect));
        self.gpu.set_still_area(area);
    }

    pub(super) fn open_polaroids(&mut self) {
        let Some(game)=self.game.as_mut() else {return;};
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
        // Made once: new ones at each opening were never given back.
        let swapped=self.controls.menu_swap_ab;
        if self.states_legend.as_ref().is_none_or(|(made,..)| *made!=swapped) {
            let gpu=&mut self.gpu;
            let mut made=|(key,label)| gpu.create_face(&hint_face(crate::controls::menu_keycap(key,swapped),label));
            let hints=[("B","Back"),("Y","Delete"),("A","Load"),("X","Undo")].map(&mut made);
            let confirm=slot_ui::CONFIRM_LEGEND.map(&mut made);
            self.states_legend=Some((swapped,hints.to_vec(),confirm.to_vec()));
        }
        if let Some((_,hints,confirm))=&self.states_legend {
            polaroids.set_hint_faces(hints.clone());
            polaroids.set_confirm_faces(confirm.clone());
        }
        if game.undo_available() {polaroids.set_undo(Some("undo"));}
        self.polaroids=Some(polaroids);
        self.update_polaroid_title();
        self.overlay=ShelfOverlay::States;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_home_consoles_state_shows_at_its_games_place_whatever_was_played_before() {
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, None).unwrap();
        let root = tempfile::tempdir().unwrap();
        engine.game = Some(crate::game::runahead_tests::idle_game(root.path(), Core::Snes9x));
        let mut shown = Vec::new();
        for left_by_a_handheld_game in [[0.0, 0.0, 240.0, 160.0], [90.0, 40.0, 300.0, 270.0]] {
            engine.gpu.set_game_area(left_by_a_handheld_game);
            engine.gpu.set_game_fit(slot_gfx::Fit::Stretch);
            engine.place_state_picture();
            shown.push(engine.gpu.still_area());
        }
        assert_eq!(shown[0], shown[1]);
        assert_eq!(Some(shown[0]), engine.gpu.game_rect().map(|rect| engine.game.as_ref().unwrap().state_picture_area(rect)));
        // A handheld's own canvas keeps its area.
        engine.gpu.set_game_fit(slot_gfx::Fit::Canvas);
        engine.place_state_picture();
        assert_eq!(engine.gpu.still_area(), [90.0, 40.0, 300.0, 270.0]);
    }
}
