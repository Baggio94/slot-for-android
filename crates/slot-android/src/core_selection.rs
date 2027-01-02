//! Per-ROM core choice, and the file names of everything slot. keeps for one
//! game. Keyed by the game's portable name (`library::game_key`) since 2.5,
//! by its Android address before: the old files are carried over when first
//! needed, and never deleted.
use std::path::{Path, PathBuf};
use slot_store::{core_for, default_core, pokemon_core, write_default_choice, Core, Platform,
    PokemonCore, SELECTED_CORE_FILE};

/// A game's file key: its portable name's stable digest.
pub fn key(uri: &str) -> String {
    fnv(&crate::library::game_key(uri))
}

/// The key slot. 2.4 and older used: the digest of the Android address.
pub fn legacy_key(uri: &str) -> String {
    fnv(uri)
}

/// The file key of a portable name (`library::game_key`).
pub fn key_of_name(name: &str) -> String {
    fnv(name)
}

fn fnv(text: &str) -> String {
    // Stable FNV-1a 64-bit digest; independent of RandomState and process.
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in text.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// `dir/<key><suffix>` for this game. A file slot. 2.4 kept under the old
/// key is copied there first, so nothing is lost; the old one stays.
pub fn game_file(dir: &Path, uri: &str, suffix: &str) -> PathBuf {
    let path = dir.join(format!("{}{suffix}", key(uri)));
    carry(&dir.join(format!("{}{suffix}", legacy_key(uri))), &path);
    path
}

/// Copies `old` to `new` when only the old one exists. The old file is
/// then kept as `<name>.carried`, so a later reset of the game's file is
/// not undone by carrying it over again.
pub fn carry(old: &Path, new: &Path) {
    if old == new || new.exists() || !old.is_file() { return; }
    if let Some(parent) = new.parent() { let _ = std::fs::create_dir_all(parent); }
    let temp = new.with_extension("carry.tmp");
    if std::fs::copy(old, &temp).is_err() { let _ = std::fs::remove_file(&temp); return; }
    if std::fs::rename(&temp, new).is_err() { let _ = std::fs::remove_file(&temp); return; }
    let mut kept = old.as_os_str().to_owned();
    kept.push(".carried");
    let _ = std::fs::rename(old, PathBuf::from(kept));
}

/// The per-game core choice made in slot. 2.4, under the new key.
fn carry_core(storage: &Path, uri: &str) {
    let (new, old) = (key(uri), legacy_key(uri));
    if new == old || slot_store::ini::value(storage, SELECTED_CORE_FILE, &new).is_some() { return; }
    if let Some(value) = slot_store::ini::value(storage, SELECTED_CORE_FILE, &old) {
        if slot_store::ini::write_entry(storage, SELECTED_CORE_FILE, &new, Some(&value)).is_ok() {
            // Moved, so choosing the default later isn't undone.
            let _ = slot_store::ini::write_entry(storage, SELECTED_CORE_FILE, &old, None);
        }
    }
}

pub fn selected(storage: &Path, uri: &str) -> Core {
    carry_core(storage, uri);
    match platform_of(uri) {
        Some(platform) => selected_for(storage, uri, platform),
        None => core_for(storage, &key(uri)),
    }
}

/// The system of a shelf cart, from the library Android handed over.
fn platform_of(uri: &str) -> Option<Platform> {
    if is_splore(uri) { return Some(Platform::Pico8); }
    let library = crate::library::LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
    library.entries.as_ref()?.iter()
        .find(|entry| entry.uri == uri)
        .and_then(|entry| Platform::parse(&entry.platform))
}

/// The core this cart actually runs on: a stale choice the platform
/// cannot run (gpSP on a GB cart, Gambatte on a GBA cart) falls back.
pub fn selected_for(storage: &Path, uri: &str, platform: Platform) -> Core {
    // Splore is the player's own PICO-8 alone: fake-08 has none.
    if platform == Platform::Pico8 && is_splore(uri) { return Core::Pico8; }
    // A Neo Geo .zip is FinalBurn Neo's, a .neo Geolith's, a SuperGrafx
    // game Beetle PCE's: the file decides (Siham 2026-11-27).
    if let Some(core) = imposed(uri, platform) { return core; }
    carry_core(storage, uri);
    let pick = slot_store::ini::value(storage, SELECTED_CORE_FILE, &key(uri))
        .as_deref().and_then(Core::parse).filter(|core| core.runs(platform));
    match pick.unwrap_or_else(|| without_a_pick(storage, uri, platform)) {
        // The player's own PICO-8 taken out of the BIOS folder: fake-08.
        Core::Pico8 if !crate::pico8::installed(storage) => Core::Fake08,
        // Only on a Pokemon game it plays, even if the ini says otherwise.
        Core::PokeDaisy if !pokedaisy_plays(uri, platform) => default_core(storage, platform),
        core => core,
    }
}

/// The core of a cart the player gave none on its board: the system's
/// Default Core, whose Auto is PokeDaisy for the Pokemon games it plays
/// (Siham 2026-12-27).
fn without_a_pick(storage: &Path, uri: &str, platform: Platform) -> Core {
    if pokedaisy_plays(uri, platform) {
        let pokedaisy = match pokemon_core(storage, platform) {
            PokemonCore::PokeDaisy => true,
            PokemonCore::PokeDaisyIfPlayed => played_on_pokedaisy(storage, uri),
            PokemonCore::Default => false,
        };
        if pokedaisy { return Core::PokeDaisy; }
    }
    default_core(storage, platform)
}

/// PokeDaisy left something of this game: a save state, or its name beside
/// the in-game save as the last to have run it (gb_core_switch.rs).
fn played_on_pokedaisy(storage: &Path, uri: &str) -> bool {
    let (saves, id) = (storage.join("Saves"), key(uri));
    if ["state", "state-generation.active"].iter()
        .any(|kind| saves.join(format!("{id}.{}.{kind}", Core::PokeDaisy.as_str())).is_file()) {
        return true;
    }
    let library = crate::library::LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
    library.entries.iter().flat_map(|entries| entries.iter()).find(|entry| entry.uri == uri)
        .is_some_and(|entry| crate::gb_core_switch::last_ran(
            &saves.join(Core::Mgba.text()).join(format!("{}.srm", entry.title.trim())), Core::PokeDaisy))
}

/// The core this cart's file imposes (Core::imposed_by), by the extension
/// the library scan saw: the ROM's own inside a ZIP, else the file's.
pub fn imposed(uri: &str, platform: Platform) -> Option<Core> {
    let library = crate::library::LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
    let entry = library.entries.as_ref()?.iter().find(|entry| entry.uri == uri)?;
    // A Neo Geo game both as a .zip and a .neo: either core (pair_neo_geo_twins).
    if !entry.twin_uri.is_empty() { return None; }
    let ext = if entry.rom_ext.is_empty() {
        entry.filename.rsplit_once('.').map_or("", |(_, ext)| ext)
    } else { entry.rom_ext.as_str() };
    Core::imposed_by(platform, ext)
}

/// PokeDaisy's chip is on this cart's board: a Pokemon game it plays, by
/// the header the library scan read (GBA game code, Game Boy title).
pub fn pokedaisy_plays(uri: &str, platform: Platform) -> bool {
    if !Core::pokedaisy_system(platform) { return false; }
    let library = crate::library::LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
    library.entries.as_ref()
        .and_then(|entries| entries.iter().find(|entry| entry.uri == uri))
        .is_some_and(|entry| slot_store::pokedaisy::plays(platform, &entry.code, &entry.gb_title))
}

/// Splore, PICO-8's own cart browser, is a cart of slot.'s own on the
/// PICO-8 shelf (library_carts): it is not a file in the ROM folder.
pub const SPLORE_URI: &str = "slot://pico8/Splore.p8";

pub fn is_splore(uri: &str) -> bool { uri == SPLORE_URI }

/// The board's pick for one cart; picking the core it starts on without
/// one clears it, so that it keeps following the Default Core.
pub fn choose(storage: &Path, uri: &str, platform: Platform, core: Core) -> std::io::Result<()> {
    let value = (core != without_a_pick(storage, uri, platform)).then(|| core.as_str());
    slot_store::ini::write_entry(storage, SELECTED_CORE_FILE, &key(uri), value)
}

/// Settings > Systems > Default Core; None is Auto.
pub fn default(storage: &Path, platform: Platform) -> Option<Core> {
    slot_store::default_choice(storage, platform)
}

/// The row's values in order: Auto first where PokeDaisy plays.
pub fn default_choices(platform: Platform) -> Vec<Option<Core>> {
    Core::pokedaisy_system(platform).then_some(None).into_iter()
        .chain([Core::primary_for(platform), Core::alternate_for(platform)].map(Some))
        .chain(Core::third_for(platform).map(Some)).collect()
}

pub fn set_default(storage: &Path, platform: Platform, choice: Option<Core>) -> std::io::Result<()> {
    let followers = followers();
    write_default_choice(storage, platform, choice, |key| !followers.contains(key))
}

/// The keys of the carts mGBA could only be the default of: a Pokemon game
/// starts on PokeDaisy, so mGBA is written for it only when the player chose
/// it. A game that isn't in the library now may be one: it isn't here.
fn followers() -> std::collections::HashSet<String> {
    let library = crate::library::LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
    library.entries.iter().flat_map(|entries| entries.iter())
        .filter(|entry| !Platform::parse(&entry.platform)
            .is_some_and(|platform| slot_store::pokedaisy::plays(platform, &entry.code, &entry.gb_title)))
        .flat_map(|entry| [fnv(library.keys.get(&entry.uri).unwrap_or(&entry.uri)), legacy_key(&entry.uri)])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn splore_is_slots_own_cart() {
        assert!(is_splore(SPLORE_URI));
        // a file of that name in the ROM folder is a cart like any other
        assert!(!is_splore("content://com.android.externalstorage.documents/tree/primary%3ARoms/document/primary%3ARoms%2Fpico8%2FSplore.p8"));
    }
    #[test]
    fn stable_unique_rom_uri_keys() {
        // A cart outside the library keeps slot. 2.4's key.
        assert_eq!(key("content://roms/1"), "cd3adfea5b691b9d");
        assert_eq!(legacy_key("content://roms/1"), "cd3adfea5b691b9d");
        assert_ne!(key("content://roms/1"), key("content://roms/2"));
        assert_ne!(key("content://roms/a"), key("content://other/a"));
    }
    #[test]
    fn an_old_file_is_carried_and_kept() {
        let dir = std::env::temp_dir().join(format!("slot-carry-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (old, new) = (dir.join("old.json"), dir.join("sub/new.json"));
        std::fs::write(&old, b"2.4").unwrap();
        carry(&old, &new);
        assert_eq!(std::fs::read(&new).unwrap(), b"2.4");
        assert_eq!(std::fs::read(dir.join("old.json.carried")).unwrap(), b"2.4", "never deleted");
        std::fs::remove_file(&new).unwrap();
        carry(&old, &new);
        assert!(!new.exists(), "a reset game stays reset");
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn core_file_matches_available_binary_names() {
        assert_eq!(Core::Mgba.as_str(), "mgba");
        assert_eq!(Core::Gpsp.as_str(), "gpsp");
        assert_eq!(Core::Gambatte.as_str(), "gambatte");
    }

    /// A storage folder of its own, and these carts as the whole library.
    /// The library is one for all the tests: one of these at a time.
    fn with_library(name: &str, carts: &[(&str, &str, &str, &str)], test: impl FnOnce(&Path)) {
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let entries: Vec<crate::library::RomEntry> = carts.iter().map(|(uri, platform, code, gb_title)|
            serde_json::from_value(serde_json::json!({ "title": uri, "filename": format!("{uri}.rom"),
                "platform": platform, "uri": uri, "code": code, "gb_title": gb_title })).unwrap()).collect();
        let library = || crate::library::LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
        let keys = crate::library::game_keys(&entries);
        let before = {
            let mut library = library();
            (library.entries.replace(std::sync::Arc::new(entries)), std::mem::replace(&mut library.keys, keys))
        };
        let dir = std::env::temp_dir().join(format!("slot-cores-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        test(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        let mut library = library();
        (library.entries, library.keys) = before;
    }
    const CARTS: [(&str, &str, &str, &str); 4] = [("emerald", "GBA", "BPEE", ""), ("advance wars", "GBA", "AWRE", ""),
        ("crystal", "GBC", "", "PM_CRYSTAL"), ("tetris", "GB", "", "TETRIS")];

    fn cores(dir: &Path) -> [Core; 4] {
        CARTS.map(|(uri, platform, ..)| selected_for(dir, uri, Platform::parse(platform).unwrap()))
    }

    #[test]
    fn the_nintendo_64s_default_core_goes_through_its_three_cores() {
        with_library("n64", &[("mario", "N64", "", "")], |dir| {
            assert_eq!(default_choices(Platform::N64),
                [Some(Core::Mupen64PlusNext), Some(Core::ParallelN64), Some(Core::Joey64)]);
            for core in default_choices(Platform::N64) {
                set_default(dir, Platform::N64, core).unwrap();
                assert_eq!(default(dir, Platform::N64), core);
                assert_eq!(Some(selected_for(dir, "mario", Platform::N64)), core);
            }
        });
    }

    #[test]
    fn on_auto_pokemon_games_start_on_pokedaisy_and_the_others_on_mgba() {
        with_library("auto", &CARTS, |dir| {
            let auto = [Core::PokeDaisy, Core::Mgba, Core::PokeDaisy, Core::Mgba];
            assert_eq!(cores(dir), auto);
            for platform in [Platform::Gba, Platform::Gb, Platform::Gbc] {
                assert_eq!(default(dir, platform), None, "{platform:?}");
                assert_eq!(default_choices(platform),
                    [None, Some(Core::Mgba), Some(Core::alternate_for(platform))], "{platform:?}");
                set_default(dir, platform, Some(Core::alternate_for(platform))).unwrap();
                set_default(dir, platform, None).unwrap();
            }
            assert_eq!(cores(dir), auto, "back on Auto");
            assert_eq!(default_choices(Platform::Snes), [Some(Core::Snes9x), Some(Core::Bsnes)]);
            assert_eq!(default(dir, Platform::Snes), Some(Core::Snes9x));
        });
    }

    #[test]
    fn a_default_core_the_player_chose_is_for_the_pokemon_games_too() {
        with_library("chosen", &CARTS, |dir| {
            for platform in [Platform::Gba, Platform::Gb, Platform::Gbc] {
                set_default(dir, platform, Some(Core::Mgba)).unwrap();
                assert_eq!(default(dir, platform), Some(Core::Mgba));
            }
            assert_eq!(cores(dir), [Core::Mgba; 4]);
            for platform in [Platform::Gba, Platform::Gb, Platform::Gbc] {
                set_default(dir, platform, Some(Core::alternate_for(platform))).unwrap();
            }
            assert_eq!(cores(dir), [Core::Gpsp, Core::Gpsp, Core::Gambatte, Core::Gambatte]);
        });
    }

    #[test]
    fn the_core_picked_with_select_wins_over_the_default_core() {
        with_library("select", &CARTS, |dir| {
            set_default(dir, Platform::Gba, Some(Core::Mgba)).unwrap();
            choose(dir, "emerald", Platform::Gba, Core::PokeDaisy).unwrap();
            assert_eq!(selected_for(dir, "emerald", Platform::Gba), Core::PokeDaisy);
            set_default(dir, Platform::Gba, Some(Core::Gpsp)).unwrap();
            assert_eq!(selected_for(dir, "emerald", Platform::Gba), Core::PokeDaisy);
            choose(dir, "emerald", Platform::Gba, Core::Gpsp).unwrap();
            assert_eq!(selected_for(dir, "emerald", Platform::Gba), Core::Gpsp);
        });
    }

    #[test]
    fn after_the_update_a_pokemon_game_played_on_pokedaisy_keeps_its_save() {
        let carts = [("emerald", "GBA", "BPEE", ""), ("ruby", "GBA", "AXVE", ""), ("fire red", "GBA", "BPRE", "")];
        with_library("update", &carts, |dir| {
            let write = |text: &str| {
                std::fs::create_dir_all(dir.join("Config")).unwrap();
                std::fs::write(dir.join(slot_store::DEFAULT_CORE_FILE), text).unwrap();
            };
            let core = |uri: &str| selected_for(dir, uri, Platform::Gba);
            // mGBA, as 3.4.0 wrote it after a turn of the row: Auto.
            write("gba = mgba\n");
            assert_eq!((default(dir, Platform::Gba), core("emerald")), (None, Core::PokeDaisy));
            write("gba = gpsp\n");
            let saves = dir.join("Saves");
            std::fs::create_dir_all(saves.join("mGBA")).unwrap();
            // Emerald saved in the game, Ruby left with a save state.
            crate::gb_core_switch::mark_battery_holder(&saves.join("mGBA/emerald.srm"), Core::PokeDaisy).unwrap();
            std::fs::write(saves.join(format!("{}.pokedaisy.state", key("ruby"))), b"state").unwrap();
            assert_eq!(default(dir, Platform::Gba), Some(Core::Gpsp));
            assert_eq!([core("emerald"), core("ruby"), core("fire red")],
                [Core::PokeDaisy, Core::PokeDaisy, Core::Gpsp]);
            // gpSP can still be given to one of them...
            choose(dir, "ruby", Platform::Gba, Core::Gpsp).unwrap();
            assert_eq!(core("ruby"), Core::Gpsp);
            // ... and chosen again on the row, it is for them all.
            set_default(dir, Platform::Gba, Some(Core::Gpsp)).unwrap();
            assert_eq!(core("emerald"), Core::Gpsp);
        });
    }

    #[test]
    fn a_pokemon_game_put_on_mgba_stays_there_when_a_default_core_changes() {
        with_library("kept", &CARTS, |dir| {
            choose(dir, "emerald", Platform::Gba, Core::Mgba).unwrap();
            // A line slot. 1.x wrote for every cart: only the default.
            slot_store::write_selected_core(dir, &key("tetris"), Core::Mgba).unwrap();
            set_default(dir, Platform::Gb, Some(Core::Gambatte)).unwrap();
            assert_eq!(selected_for(dir, "emerald", Platform::Gba), Core::Mgba);
            assert_eq!(selected_for(dir, "tetris", Platform::Gb), Core::Gambatte);
        });
    }
}
