//! Settings > Systems > Nintendo 64 > HD Textures (3.5.0, Siham 2026-12-27):
//! a game a row, the ones with a pack in the slot. folder or one to
//! download. Kotlin (MainTextures, TextureShelf) knows both and hands the
//! rows over; A on one opens its window there.
use super::*;

/// A row: `id`, the name GLideN64 gives its game; `value`, ON, OFF, UPDATE,
/// PAUSED or the size there is to download.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub(crate) struct TextureRow {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) value: String,
}

/// The rows Kotlin sent last; none yet since slot. started: Loading.
pub(crate) static TEXTURES_LIST: Mutex<Option<Vec<TextureRow>>> = Mutex::new(None);
/// What the page asks of Kotlin ("refresh", "open:<id>"), with
/// TEXTURES_ACTION.
pub(crate) static TEXTURES_COMMANDS: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
const TEXTURES_ACTION: i32 = 105;
/// MENU_TEXT's HD Textures: a game's own switch in its Screen page, this
/// page's row in the Nintendo 64's settings.
pub(super) const HD_TEXTURES: usize = 219;

impl Engine {
    fn textures_command(command: String) {
        TEXTURES_COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).push_back(command);
        UI_ACTION.lock().unwrap_or_else(|e| e.into_inner()).push_back(TEXTURES_ACTION);
    }

    pub(super) fn open_textures(&mut self, from: ShelfOverlay) {
        self.open_organizer_page(organizer_ui::OrgPage::Textures, from);
        Self::textures_command("refresh".into());
    }

    /// A on a row: Kotlin's window over the page, which waits for it.
    pub(super) fn open_texture_window(&mut self, id: &str) {
        if self.external_pending { return; }
        Self::textures_command(format!("open:{id}"));
        self.external_pending = true;
    }
}

/// An N64 game's own HD Textures, as its Screen page shows it on the core
/// it starts on; ParaLLEl has none: Mupen64Plus-Next's.
pub(crate) fn game_textures(root: &std::path::Path, uri: &str) -> bool {
    let core = match core_selection::selected_for(root, uri, Platform::N64) {
        Core::Joey64 => Core::Joey64,
        _ => Core::Mupen64PlusNext,
    };
    EmulationProfile::load(root, uri, core).and_then(|p| p.n64_textures_override).unwrap_or(true)
}

/// Turned on or off for the game, on both cores that show them.
pub(crate) fn set_game_textures(root: &std::path::Path, uri: &str, on: bool) -> std::io::Result<()> {
    for core in [Core::Mupen64PlusNext, Core::Joey64] {
        let profile = match EmulationProfile::load(root, uri, core) {
            Some(profile) => profile,
            // On unless turned off: nothing to keep.
            None if on => continue,
            None => EmulationProfile::default(),
        };
        EmulationProfile { n64_textures_override: Some(on), ..profile }.save(root, uri, core)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hd_textures_turned_off_from_the_page_are_off_in_the_game_on_either_core() {
        let root = std::env::temp_dir().join(format!("slot-textures-page-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (game, other) = ("content://roms/Super Mario 64.z64", "content://roms/Mario Kart 64.z64");
        assert!(game_textures(&root, game), "on unless turned off");
        set_game_textures(&root, game, true).unwrap();
        assert_eq!(EmulationProfile::load(&root, game, Core::Joey64), None, "nothing kept for nothing");
        // Widescreen changed in the game stays as it was.
        let own = EmulationProfile { n64_widescreen_override: Some(false), ..Default::default() };
        own.save(&root, game, Core::Mupen64PlusNext).unwrap();
        set_game_textures(&root, game, false).unwrap();
        for core in [Core::Mupen64PlusNext, Core::Joey64] {
            let profile = EmulationProfile::load(&root, game, core).unwrap();
            let mut view = crate::settings::Settings::first_install_defaults();
            profile.apply_visual_and_gameplay(&mut view, Platform::N64);
            assert!(!crate::settings::CoreExtras::of(&view).n64_textures, "{core:?}");
        }
        assert!(!game_textures(&root, game));
        assert!(game_textures(&root, other), "that game's alone");
        set_game_textures(&root, game, true).unwrap();
        assert!(game_textures(&root, game));
        assert_eq!(EmulationProfile::load(&root, game, Core::Mupen64PlusNext).unwrap().n64_widescreen_override, Some(false));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_nintendo_64_page_lists_hd_textures_just_before_controls() {
        let (rows, keys) = Engine::system_page(Platform::N64);
        assert_eq!(rows[rows.len() - 2..], [HD_TEXTURES, 125], "{rows:?}");
        assert_eq!(keys.len(), rows.len());
        assert_eq!(keys[keys.len() - 2], usize::MAX, "a page, not a value");
        for platform in Platform::ALL.into_iter().filter(|p| *p != Platform::N64) {
            assert!(!Engine::system_page(platform).0.contains(&HD_TEXTURES), "{platform:?}");
        }
    }
}
