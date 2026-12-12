//! The player's own themes: theme files in Themes/ among slot.'s files,
//! which the slot. folder brings (docs/THEMES.md). Read before the
//! settings at start, so a theme chosen among them is found, and again when
//! the folder brings looks; their names are value faces in Settings.
use super::*;

/// Reads Themes/ under `root` and offers its themes beside the built-in
/// ones. What is wrong with a file goes to the log, and comes back.
pub(super) fn load_player_themes(root: &Path) -> Vec<String> {
    let (themes, problems) = slot_ui::themes::read_player_themes(&root.join("Themes"));
    for problem in &problems {
        crate::log_warn(&format!("Theme {problem}"));
    }
    slot_ui::themes::set_player_themes(themes);
    problems
}

impl Engine {
    /// The themes' names in Settings, after SETTING_VALUE_NAMES, in
    /// slot_ui::themes::all()'s order.
    pub(super) fn refresh_theme_faces(&mut self) {
        let themes = slot_ui::themes::all();
        for (i, theme) in themes.iter().enumerate() {
            let face = quick_value_face(&theme.name, true);
            match self.setting_values.get_mut(THEME_VALUES + i) {
                Some(slot) => {
                    self.gpu.update_face(slot.0, &face);
                    *slot = (slot.0, face.w, face.h);
                }
                None => {
                    let tex = self.gpu.create_face(&face);
                    self.setting_values.push((tex, face.w, face.h));
                }
            }
        }
        self.setting_values.truncate(THEME_VALUES + themes.len());
    }

    /// The slot. folder brought looks: the player's themes read again, the
    /// theme on screen redrawn from its file, and a new problem said once.
    pub(super) fn refresh_player_themes(&mut self, root: &Path) {
        let problems = load_player_themes(root);
        if problems != self.theme_problems {
            if let Some(first) = problems.iter().find(|p| !self.theme_problems.contains(p)) {
                set_message(format!("Theme {first}"));
            }
            self.theme_problems = problems;
        }
        self.refresh_theme_faces();
        // The theme on screen may have changed in its file, or gone (then
        // Dark's colours, until another is chosen).
        self.apply_appearance();
    }
}
