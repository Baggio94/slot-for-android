//! A game started by another app: a frontend (ES-DE, Daijisho, Beacon,
//! Cocoon...) hands slot. a ROM file, as it would RetroArch or a standalone
//! emulator. slot. finds the game in its own library, puts its cart in (at
//! once, or with the animation: Settings > Systems > Android > Frontend
//! Animation), and goes back to the frontend once the game is ejected and
//! saved. A frontend may name the core ("core" extra: mgba, gpsp,
//! gambatte, pokedaisy...), for that launch only. A second game asked while
//! one plays: the first is saved and ejected, then the second goes in.
use super::*;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU8};

/// What a frontend asked for (MainActivity.acceptFrontendLaunch).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FrontendAsk {
    /// The address the frontend handed over (content:// or file://).
    pub uri: String,
    /// The file's name, as Android gave it (may be empty).
    pub name: String,
    /// A library key (`gba/pokemon emerald.gba`), from apps that send one.
    pub key: String,
    /// The core asked for, empty or "auto" for slot.'s own choice.
    pub core: String,
}

/// The frontend's game from its ask to its eject.
#[derive(Default)]
pub(super) struct Frontend {
    ask: Option<(FrontendAsk, Instant)>,
    /// The cart the frontend started, by its library address.
    playing: Option<String>,
    /// The core the frontend chose for that cart, this launch only.
    core: Option<(String, Core)>,
    /// The game playing was asked to eject for the next one.
    eject_asked: bool,
    /// Its game ejected: back to the frontend once the save is written.
    leaving: bool,
    /// When slot. told Android to go back to the frontend.
    left_at: Option<Instant>,
}

/// The eject's save, for the way back: 0 being written, 1 written, 2 failed.
static SAVED: AtomicU8 = AtomicU8::new(0);
/// slot. may go back to the frontend (MainActivity, its 100 ms pulse).
pub(super) static LEAVE: AtomicBool = AtomicBool::new(false);

/// How long an ask waits for the library (a cold start) or the game before
/// it is given up.
const ASK_WAIT: Duration = Duration::from_secs(30);
/// How long a game the library doesn't hold is looked for: a just-started
/// slot. may still be reading its library.
const NOT_FOUND_WAIT: Duration = Duration::from_secs(4);
/// Frontend Animation off: the screen stays dark, the cart in, this long
/// after slot. asked to go back (Android takes a moment to switch), so the
/// cart is never seen coming out.
const DARK_UNTIL_GONE: Duration = Duration::from_millis(1500);

impl Engine {
    /// MainActivity's frontend launch (Input::FrontendLaunch).
    pub(super) fn frontend_asked(&mut self, ask: FrontendAsk) {
        crate::log_info(&format!("Frontend launch asked: {} ({}), core {:?}",
            ask.name, ask.uri, ask.core));
        self.frontend.ask = Some((ask, Instant::now()));
        self.frontend.eject_asked = false;
        self.step_frontend();
    }

    /// The core this launch runs on: the frontend's choice for its cart,
    /// else the player's (core_selection::selected_for).
    pub(super) fn core_for_launch(&self, storage: &Path, uri: &str, platform: Platform) -> Core {
        match &self.frontend.core {
            Some((asked, core)) if asked == uri => *core,
            _ => core_selection::selected_for(storage, uri, platform),
        }
    }

    /// The cart that went in is no longer the frontend's choice of core
    /// (cancelled, or ejected).
    pub(super) fn frontend_cart_out(&mut self) {
        self.frontend.core = None;
    }

    /// The game's eject (finish_game_eject): back to the frontend once it is
    /// saved, unless another game was asked meanwhile. Returns whether the
    /// eject's save must report to SAVED.
    pub(super) fn frontend_ejecting(&mut self, saved: bool) -> bool {
        self.frontend.core = None;
        let ours = self.frontend.playing.is_some()
            && self.frontend.playing == self.requested_uri;
        self.frontend.playing = None;
        if !ours || self.frontend.ask.is_some() { return false; }
        self.frontend.leaving = true;
        // Ejected without saving (chosen after SAVE FAILED, or nothing to
        // save): nothing to wait for.
        SAVED.store(if saved { 0 } else { 1 }, Ordering::Release);
        if !self.settings.frontend_animation { self.eject_sound_armed = false; }
        saved
    }

    /// The eject's save written (or not), off the engine's thread.
    pub(super) fn frontend_saved(ok: bool) {
        SAVED.store(if ok { 1 } else { 2 }, Ordering::Release);
    }

    /// Each frame: the ask waiting for its turn, the way back.
    pub(super) fn step_frontend(&mut self) {
        let animated = self.settings.frontend_animation;
        if self.frontend.leaving {
            match SAVED.load(Ordering::Acquire) {
                // The screen's power-off seen whole, then (with the
                // animation) the cart out too.
                1 if !self.exiting_screen && (!animated || self.progress <= 0.0) => {
                    self.frontend.leaving = false;
                    self.frontend.left_at = Some(Instant::now());
                    crate::log_info("Frontend game ejected: back to the frontend");
                    LEAVE.store(true, Ordering::Release);
                }
                // Not saved: slot. stays, its message on screen.
                2 => self.frontend.leaving = false,
                _ => {}
            }
        }
        // Without the animation, the dark screen over the seated cart holds
        // until slot. is gone: no cart coming out.
        let going = self.frontend.leaving
            || self.frontend.left_at.is_some_and(|at| at.elapsed() < DARK_UNTIL_GONE);
        if !going { self.frontend.left_at = None; }
        if going && !animated && self.game.is_none() && !self.inserted && self.progress > 0.0 {
            self.eject_hold_remaining = self.eject_hold_remaining.max(0.05);
        }
        let Some((ask, at)) = self.frontend.ask.clone() else { return };
        if at.elapsed() > ASK_WAIT {
            self.frontend.ask = None;
            set_message("The game from the frontend couldn't start.".into());
            return;
        }
        let found = {
            let library = crate::library::LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
            match library.entries.as_ref() {
                None => return,
                Some(entries) => find_game(entries, &library.keys, &ask),
            }
        };
        let Some(uri) = found else {
            if at.elapsed() < NOT_FOUND_WAIT { return; }
            self.frontend.ask = None;
            set_message(format!("{} isn't in slot.'s library: check Library > Choose ROM Folder.",
                display_name(&ask)));
            return;
        };
        self.frontend_play(&ask, uri);
    }

    /// The frontend's game, found in the library at `uri`: swapped in for
    /// the one playing, or put in once the shelf is free.
    fn frontend_play(&mut self, ask: &FrontendAsk, uri: String) {
        // A game playing: the same one goes on, another one is saved and
        // ejected first (hot swap).
        if let Some(game) = self.game.as_ref() {
            if self.requested_uri.as_deref() == Some(uri.as_str()) {
                self.frontend.ask = None;
                self.frontend.playing = Some(uri);
                return;
            }
            if game.linked() {
                self.frontend.ask = None;
                set_message("Leave Multiplayer before starting another game.".into());
                return;
            }
            if matches!(self.overlay, ShelfOverlay::EjectFailed { .. }) { return; }
            if self.frontend.eject_asked {
                // Its eject was cancelled (SAVE FAILED, Cancel): it stays.
                self.frontend.ask = None;
                self.frontend.eject_asked = false;
                return;
            }
            self.frontend.eject_asked = true;
            self.on_exit_game();
            return;
        }
        // A cart going in or coming out: its turn comes after.
        if self.inserted || self.progress > 0.0 || self.exiting_screen { return; }
        let place = self.shelves.iter().enumerate()
            .filter(|(rack, _)| *rack != RECENTS_RACK)
            .find_map(|(rack, shelf)| shelf.carts.iter()
                .position(|cart| cart.rom.to_string_lossy() == uri)
                .map(|index| (rack, index)));
        let Some((rack, index)) = place else {
            self.frontend.ask = None;
            set_message(format!("{} is hidden on its shelf.", display_name(ask)));
            return;
        };
        self.frontend.ask = None;
        self.frontend.eject_asked = false;
        // The shelf as A finds it: no menu, the cart chosen.
        if matches!(self.overlay, ShelfOverlay::Multiplayer) { self.cancel_link_discovery(); }
        self.overlay = ShelfOverlay::None;
        self.picker = None;
        if self.active != rack { self.shelves[self.active].release_hold(); }
        self.active = rack;
        self.shelves[rack].index = index;
        self.remember_shelf_group();
        self.letter_shown_at = None;
        self.platform_shown_at = Some(Instant::now());
        self.last_cart_navigation = Instant::now();
        let platform = self.shelves[rack].carts[index].platform;
        self.frontend.core = frontend_core(asked_core(ask), &uri, platform).map(|core| (uri.clone(), core));
        self.handle(Input::Key(96, true));
        self.handle(Input::Key(96, false));
        if !self.inserted {
            self.frontend.core = None;
            return;
        }
        self.frontend.playing = Some(uri);
        if !self.settings.frontend_animation {
            // Seated at once: no slide, no insert sound; the core opens as
            // soon as the ROM is ready (open_core_during_insert).
            self.progress = 1.0;
            self.insert_started = Some(Instant::now() - Duration::from_secs_f32(INSERT_S));
            self.a_down_at = None;
        }
    }
}

/// The name the player knows the game by, for a message.
fn display_name(ask: &FrontendAsk) -> String {
    let name = if ask.name.is_empty() { file_name(&document_path(&ask.uri)) } else { ask.name.clone() };
    if name.is_empty() { "This game".into() } else { name }
}

/// The core the ask names; a .neo file handed over alone asks for Geolith,
/// the only core that reads it (its cart may start on FinalBurn Neo).
fn asked_core(ask: &FrontendAsk) -> &str {
    let named = squash(&ask.core);
    let name = if ask.name.is_empty() { document_path(&ask.uri) } else { ask.name.clone() };
    if (named.is_empty() || named == "auto") && name.to_ascii_lowercase().ends_with(".neo") {
        return "geolith";
    }
    &ask.core
}

/// The core a frontend asked for, if this cart can run on it: by its
/// libretro name (mgba, gpsp, gambatte, pokedaisy, mupen64plus_next...) or
/// its own (mGBA, Genesis Plus GX...), any case, spaces and signs left out.
/// "auto" or nothing: slot.'s own choice. PokeDaisy only on the Pokemon
/// games it plays; a file that decides its core (a Neo Geo .neo) keeps it.
fn frontend_core(asked: &str, uri: &str, platform: Platform) -> Option<Core> {
    let wanted = squash(asked);
    if wanted.is_empty() || wanted == "auto" || wanted == "slot" { return None; }
    let core = core_named(&wanted)?;
    if core == Core::Android || !core.runs(platform) {
        set_message(format!("{} doesn't play this system: slot.'s choice instead.", core.text()));
        return None;
    }
    if core == Core::PokeDaisy && !core_selection::pokedaisy_plays(uri, platform) {
        set_message("PokeDaisy plays the Pokemon games only: slot.'s choice instead.".into());
        return None;
    }
    if core_selection::imposed(uri, platform).is_some_and(|imposed| imposed != core) { return None; }
    Some(core)
}

fn core_named(wanted: &str) -> Option<Core> {
    let alias = match wanted {
        "mupen" | "mupen64plus" | "mupen64" => Some(Core::Mupen64PlusNext),
        "parallel" | "parallel64" => Some(Core::ParallelN64),
        "gpgx" | "genesisplus" => Some(Core::GenesisPlusGx),
        "beetlengp" | "neopop" => Some(Core::Neopop),
        "beetlewswan" | "wswan" => Some(Core::BeetleCygne),
        "pcefast" => Some(Core::BeetlePceFast),
        "finalburn" | "finalburnneo" => Some(Core::FbNeo),
        _ => None,
    };
    alias.or_else(|| Core::ALL.into_iter()
        .find(|core| squash(core.as_str()) == wanted || squash(core.text()) == wanted))
}

/// Lower case letters and digits only.
fn squash(name: &str) -> String {
    name.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

/// The library's cart for a frontend's file: by its library key, then the
/// same file (the frontend and slot. reading the same folder, by different
/// addresses), then its name (the system's folder deciding between
/// namesakes).
fn find_game(entries: &[crate::library::RomEntry], keys: &BTreeMap<String, String>,
             ask: &FrontendAsk) -> Option<String> {
    if !ask.key.is_empty() {
        if let Some((uri, _)) = keys.iter().find(|(_, key)| key.eq_ignore_ascii_case(ask.key.trim())) {
            return Some(uri.clone());
        }
    }
    let path = document_path(&ask.uri);
    if !path.is_empty() {
        if let Some(entry) = entries.iter().find(|entry| document_path(&entry.uri) == path) {
            return Some(entry.uri.clone());
        }
    }
    let name = if ask.name.is_empty() { file_name(&path) } else { ask.name.clone() };
    if name.is_empty() { return None; }
    // A Neo Geo .neo whose game is on the shelf as its .zip set: that cart.
    if let Some(entry) = entries.iter().find(|entry| {
        let twin = document_path(&entry.twin_uri);
        !twin.is_empty() && (twin == path || file_name(&twin).eq_ignore_ascii_case(&name))
    }) {
        return Some(entry.uri.clone());
    }
    let namesakes: Vec<&crate::library::RomEntry> = entries.iter()
        .filter(|entry| entry_name(entry).eq_ignore_ascii_case(&name))
        .collect();
    if namesakes.len() <= 1 { return namesakes.first().map(|entry| entry.uri.clone()); }
    // Several: the one in the system the frontend's folders name, the
    // closest path after that.
    let systems: Vec<Platform> = path.split(['/', ':']).filter_map(folder_system).collect();
    namesakes.iter()
        .max_by_key(|entry| {
            let system = Platform::parse(&entry.platform).is_some_and(|p| systems.contains(&p));
            (system, common_tail(&document_path(&entry.uri), &path))
        })
        .map(|entry| entry.uri.clone())
}

fn entry_name(entry: &crate::library::RomEntry) -> String {
    if entry.filename.is_empty() { file_name(&document_path(&entry.uri)) } else { entry.filename.clone() }
}

/// How many folders and file name two paths share from their end.
fn common_tail(a: &str, b: &str) -> usize {
    a.rsplit(['/', ':']).zip(b.rsplit(['/', ':']))
        .take_while(|(x, y)| x.eq_ignore_ascii_case(y)).count()
}

fn file_name(path: &str) -> String {
    path.rsplit(['/', ':']).next().unwrap_or_default().to_owned()
}

/// A file's place on the device, the same for every app's address of it:
/// `primary:ROMs/gba/game.gba` for the documents of Android's storage
/// (content://.../document/primary%3AROMs%2Fgba%2Fgame.gba), and for a
/// file path (/storage/emulated/0/ROMs/gba/game.gba) or an app's own
/// provider that keeps one. Else the address's last part.
fn document_path(uri: &str) -> String {
    let decoded = percent_decode(uri);
    if let Some(at) = uri.rfind("/document/") {
        return percent_decode(&uri[at + "/document/".len()..]);
    }
    for (start, volume) in [("/storage/emulated/0/", "primary"), ("/sdcard/", "primary")] {
        if let Some(at) = decoded.find(start) {
            return format!("{volume}:{}", &decoded[at + start.len()..]);
        }
    }
    if let Some(at) = decoded.find("/storage/") {
        let rest = &decoded[at + "/storage/".len()..];
        if let Some((volume, path)) = rest.split_once('/') {
            return format!("{volume}:{path}");
        }
    }
    decoded.rsplit('/').next().unwrap_or_default().to_owned()
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
            if let Some(byte) = hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The system a folder of a frontend's ROM tree names: slot.'s own folder
/// names and ES-DE's, RetroArch's and other frontends' usual ones.
fn folder_system(folder: &str) -> Option<Platform> {
    let name = squash(folder);
    Some(match name.as_str() {
        "gba" | "gameboyadvance" => Platform::Gba,
        "gb" | "gameboy" => Platform::Gb,
        "gbc" | "gameboycolor" => Platform::Gbc,
        "nes" | "famicom" | "fc" => Platform::Nes,
        "snes" | "sfc" | "superfamicom" | "supernintendo" => Platform::Snes,
        "md" | "megadrive" | "genesis" => Platform::Md,
        "sms" | "mastersystem" | "mark3" => Platform::Sms,
        "gg" | "gamegear" => Platform::Gg,
        "ngp" | "ngpc" | "neogeopocket" | "neogeopocketcolor" => Platform::Ngp,
        "ws" | "wsc" | "wonderswan" | "wonderswancolor" => Platform::Ws,
        "lynx" | "atarilynx" => Platform::Lynx,
        "pokemini" | "pokemonmini" => Platform::Pokemini,
        "pico8" => Platform::Pico8,
        "neogeo" => Platform::NeoGeo,
        "pce" | "pcengine" | "tg16" | "turbografx16" | "supergrafx" => Platform::Pce,
        "32x" | "sega32x" => Platform::Sega32x,
        "n64" | "nintendo64" => Platform::N64,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::RomEntry;

    fn entry(uri: &str, filename: &str, platform: &str) -> RomEntry {
        serde_json::from_value(serde_json::json!({
            "title": filename, "filename": filename, "platform": platform, "uri": uri,
        })).expect("entry")
    }

    fn ask(uri: &str, name: &str) -> FrontendAsk {
        FrontendAsk { uri: uri.into(), name: name.into(), key: String::new(), core: String::new() }
    }

    const SLOT_TREE: &str = "content://com.android.externalstorage.documents/tree/primary%3AROMs/document/";

    #[test]
    fn a_document_has_one_path_for_every_app() {
        assert_eq!(document_path(&format!("{SLOT_TREE}primary%3AROMs%2Fgba%2FGame%20One.gba")),
            "primary:ROMs/gba/Game One.gba");
        assert_eq!(document_path(
            "content://com.android.externalstorage.documents/document/primary%3AROMs%2Fgba%2FGame%20One.gba"),
            "primary:ROMs/gba/Game One.gba");
        assert_eq!(document_path("file:///storage/emulated/0/ROMs/gba/Game%20One.gba"),
            "primary:ROMs/gba/Game One.gba");
        assert_eq!(document_path("file:///storage/1A2B-3C4D/ROMs/gb/x.gb"), "1A2B-3C4D:ROMs/gb/x.gb");
        assert_eq!(document_path("content://org.es_de.frontend.provider/root/storage/emulated/0/ROMs/gb/x.gb"),
            "primary:ROMs/gb/x.gb");
        assert_eq!(percent_decode("a%2"), "a%2");
    }

    #[test]
    fn the_frontend_s_file_is_found_in_the_library() {
        let entries = vec![
            entry(&format!("{SLOT_TREE}primary%3AROMs%2Fgba%2FGame.gba"), "Game.gba", "GBA"),
            entry(&format!("{SLOT_TREE}primary%3AROMs%2Fgb%2FTwin.zip"), "Twin.zip", "GB"),
            entry(&format!("{SLOT_TREE}primary%3AROMs%2Fgbc%2FTwin.zip"), "Twin.zip", "GBC"),
        ];
        let keys = BTreeMap::from([(entries[0].uri.clone(), "gba/game.gba".to_owned())]);
        // The same document by another app's tree.
        let other = "content://com.android.externalstorage.documents/tree/primary%3A/document/primary%3AROMs%2Fgba%2FGame.gba";
        assert_eq!(find_game(&entries, &keys, &ask(other, "")), Some(entries[0].uri.clone()));
        // A copy elsewhere: by its name.
        assert_eq!(find_game(&entries, &keys, &ask("content://x.provider/files/game.GBA", "game.GBA")),
            Some(entries[0].uri.clone()));
        // Namesakes: the frontend's folder names the system.
        assert_eq!(find_game(&entries, &keys, &ask("file:///storage/emulated/0/Games/gameboycolor/Twin.zip", "")),
            Some(entries[2].uri.clone()));
        assert_eq!(find_game(&entries, &keys, &ask("file:///storage/emulated/0/Games/gb/Twin.zip", "")),
            Some(entries[1].uri.clone()));
        // By the library's key.
        let mut by_key = ask("", "");
        by_key.key = "GBA/Game.gba".into();
        assert_eq!(find_game(&entries, &keys, &by_key), Some(entries[0].uri.clone()));
        assert_eq!(find_game(&entries, &keys, &ask("file:///sdcard/ROMs/gba/Missing.gba", "")), None);
    }

    #[test]
    fn a_neo_file_starts_the_cart_it_shares_with_its_zip_on_geolith() {
        let mut cart = entry(&format!("{SLOT_TREE}primary%3AROMs%2Fneogeo%2Fmslug2.zip"), "mslug2.zip", "NEOGEO");
        cart.twin_uri = format!("{SLOT_TREE}primary%3AROMs%2Fneogeo%2FMetal%20Slug%202%20(mslug2).neo");
        let entries = vec![cart];
        let keys = BTreeMap::new();
        let neo = ask("file:///sdcard/ROMs/neogeo/Metal%20Slug%202%20(mslug2).neo", "");
        assert_eq!(find_game(&entries, &keys, &neo), Some(entries[0].uri.clone()));
        let copy = ask("content://x.provider/1", "metal slug 2 (mslug2).neo");
        assert_eq!(find_game(&entries, &keys, &copy), Some(entries[0].uri.clone()));
        assert_eq!(asked_core(&neo), "geolith");
        let zip = ask("file:///sdcard/ROMs/neogeo/mslug2.zip", "");
        assert_eq!(find_game(&entries, &keys, &zip), Some(entries[0].uri.clone()));
        assert_eq!(asked_core(&zip), "");
        assert_eq!(find_game(&entries, &keys, &ask("file:///sdcard/ROMs/neogeo/garou.neo", "")), None);
    }

    #[test]
    fn a_frontend_names_its_core_its_own_way() {
        assert_eq!(core_named(&squash("mgba")), Some(Core::Mgba));
        assert_eq!(core_named(&squash("Genesis Plus GX")), Some(Core::GenesisPlusGx));
        assert_eq!(core_named(&squash("genesis_plus_gx")), Some(Core::GenesisPlusGx));
        assert_eq!(core_named(&squash("PokeDaisy")), Some(Core::PokeDaisy));
        assert_eq!(core_named(&squash("Mupen64Plus-Next")), Some(Core::Mupen64PlusNext));
        assert_eq!(core_named(&squash("parallel_n64")), Some(Core::ParallelN64));
        assert_eq!(core_named("nothing"), None);
        assert_eq!(frontend_core("auto", "content://x", Platform::Gba), None);
        assert_eq!(frontend_core("", "content://x", Platform::Gba), None);
        assert_eq!(frontend_core("gpsp", "content://x", Platform::Gba), Some(Core::Gpsp));
        // gpSP doesn't play the Game Boy.
        assert_eq!(frontend_core("gpsp", "content://x", Platform::Gb), None);
    }

    #[test]
    fn a_frontend_game_goes_straight_in_and_slot_goes_back_once_it_is_out() {
        let _surface = slot_gfx::TestEgl::new();
        let entries: Vec<RomEntry> = serde_json::from_str(
            r#"[{"title":"Front","platform":"GBA","uri":"content://frontend-test/Front.gba","code":"AFRE"}]"#).unwrap();
        let mut engine = Engine::new(1, Some(&entries)).unwrap();
        let uri = "content://frontend-test/Front.gba".to_owned();
        let asked = FrontendAsk { uri: uri.clone(), name: "Front.gba".into(), key: String::new(),
            core: "gpsp".into() };
        engine.frontend.ask = Some((asked.clone(), Instant::now()));
        engine.overlay = ShelfOverlay::Menu { row: 0 };
        engine.frontend_play(&asked, uri.clone());
        assert!(engine.frontend.ask.is_none());
        assert_eq!(engine.overlay, ShelfOverlay::None, "no menu over the game");
        assert!(engine.inserted, "the cart went in");
        assert_eq!(engine.progress, 1.0, "Frontend Animation off: seated at once");
        assert_eq!(engine.requested_uri.as_deref(), Some(uri.as_str()));
        assert_eq!(engine.frontend.core, Some((uri.clone(), Core::Gpsp)), "the frontend's core, this launch");
        // Ejected (nothing to save here): back to the frontend.
        LEAVE.store(false, Ordering::Release);
        engine.finish_game_eject(false, None);
        assert!(engine.frontend.core.is_none());
        engine.step_frontend();
        assert!(LEAVE.swap(false, Ordering::AcqRel), "slot. goes back to the frontend");
        assert!(engine.eject_hold_remaining > 0.0, "the screen stays dark, the cart in, until slot. is gone");
        // With the animation, the cart slides in.
        engine.settings.frontend_animation = true;
        engine.frontend.ask = Some((asked.clone(), Instant::now()));
        engine.progress = 0.0;
        engine.exiting_screen = false;
        engine.frontend_play(&asked, uri.clone());
        assert!(engine.inserted && engine.progress < 1.0);
    }

    #[test]
    fn frontends_folders_name_their_systems() {
        assert_eq!(folder_system("megadrive"), Some(Platform::Md));
        assert_eq!(folder_system("Sega 32X"), Some(Platform::Sega32x));
        assert_eq!(folder_system("ROMs"), None);
    }
}
