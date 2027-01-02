//! Reversible library organization. Only metadata lives here, never a ROM,
//! artwork, save or state. Keep the two scopes independent; changing a
//! preference selects a scope, it never copies over the other one.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io;
use std::path::Path;
use std::sync::Mutex;
use slot_store::{Cart, Platform};

pub const MAX_COLLECTIONS: usize = 24;
const SHARED: &str = "Config/library-organizer.json";
const LOCAL: &str = "library-organizer-local.json";
const SCOPES: &str = "library-organizer-scopes.json";
static EDIT: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Collection {
    pub id: String,
    pub slot: usize,
    pub name: String,
    pub games: BTreeSet<String>,
    /// None keeps the original alphabetical view. The optional list is an
    /// order over portable IDs, including temporarily unavailable games.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_order: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wallpaper: Option<crate::settings::WallpaperPick>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Data {
    pub collections: Vec<Collection>,
    pub hidden_games: BTreeSet<String>,
    pub hidden_systems: BTreeSet<String>,
    pub hidden_collections: BTreeSet<String>,
    /// The systems' order on Shelves and the carousel, set on Shelves
    /// (beta17.1); kept with the hidden systems. Empty: slot.'s own order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub system_order: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scopes {
    pub collections: bool,
    pub hidden_games: bool,
    pub hidden_systems: bool,
    pub hidden_collections: bool,
}
impl Default for Scopes {
    fn default() -> Self {
        Self { collections: true, hidden_games: false, hidden_systems: false, hidden_collections: false }
    }
}

fn read<T: for<'a> Deserialize<'a> + Default>(root: &Path, path: &str) -> io::Result<T> {
    match std::fs::read(root.join(path)) {
        Ok(bytes) => {
            if bytes.len() > 8 * 1024 * 1024 { return Err(io::Error::other("Organizer file too large")); }
            serde_json::from_slice(&bytes).map_err(io::Error::other)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e),
    }
}
fn write<T: Serialize>(root: &Path, path: &str, data: &T) -> io::Result<()> {
    let path = root.join(path);
    if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
    let bytes = serde_json::to_vec_pretty(data).map_err(io::Error::other)?;
    if bytes.len() > 8 * 1024 * 1024 { return Err(io::Error::other("Organizer file too large")); }
    slot_store::atomic_write(&path, &bytes)
}
/// A place from 0 to MAX_COLLECTIONS - 1 for each collection: one written by
/// hand or by a script (to follow ES-DE's, #189) may have a place past the
/// last one, or another's. Each keeps its own where it can, the others take
/// the free ones. Those left without any stay in the file, out of sight.
fn seat(collections: &mut [Collection]) {
    let mut ids = HashSet::new();
    let mut taken = HashSet::new();
    let mut waiting = Vec::new();
    for (at, c) in collections.iter().enumerate() {
        if c.id.is_empty() || c.name.trim().is_empty() || !ids.insert(c.id.clone()) { continue; }
        if c.slot >= MAX_COLLECTIONS || !taken.insert(c.slot) { waiting.push(at); }
    }
    let mut free = (0..MAX_COLLECTIONS).filter(|slot| !taken.contains(slot));
    for at in waiting {
        collections[at].slot = free.next().unwrap_or(collections[at].slot.max(MAX_COLLECTIONS));
    }
}

fn effective(shared: &Data, local: &Data, scopes: &Scopes) -> Data {
    let mut result = Data {
        collections: if scopes.collections { shared.collections.clone() } else { local.collections.clone() },
        hidden_games: if scopes.hidden_games { shared.hidden_games.clone() } else { local.hidden_games.clone() },
        hidden_systems: if scopes.hidden_systems { shared.hidden_systems.clone() } else { local.hidden_systems.clone() },
        hidden_collections: if scopes.hidden_collections { shared.hidden_collections.clone() } else { local.hidden_collections.clone() },
        system_order: if scopes.hidden_systems { shared.system_order.clone() } else { local.system_order.clone() },
    };
    seat(&mut result.collections);
    let mut ids = HashSet::new();
    let mut slots = HashSet::new();
    result.collections.retain(|c| c.slot < MAX_COLLECTIONS && !c.id.is_empty()
        && !c.name.trim().is_empty() && ids.insert(c.id.clone()) && slots.insert(c.slot));
    result
}

/// Where each category is kept now (Library Preferences).
pub fn scopes(root: &Path) -> Scopes { read(root, SCOPES).unwrap_or_default() }

pub fn load(root: Option<&Path>) -> Data {
    let Some(root) = root else { return Data::default() };
    // A corrupt scope file does not prevent boot. Mutations below, however,
    // fail rather than overwrite any unreadable preference or collection.
    let (shared, local): (Data, Data) = (read(root, SHARED).unwrap_or_default(), read(root, LOCAL).unwrap_or_default());
    let scopes: Scopes = read(root, SCOPES).unwrap_or_default();
    let data = effective(&shared, &local, &scopes);
    let kept = if scopes.collections { &shared } else { &local }.collections.len();
    if kept > data.collections.len() {
        crate::log_warn(&format!("Organizer: {} collections of {kept} not shown ({MAX_COLLECTIONS} at most, each with a name and an id of its own)",
            kept - data.collections.len()));
    }
    data
}

/// Unlike a filename-only key, a path relative to the selected ROM root
/// stays distinct even when a second ROM with the same filename is added.
/// The Android tree ID / SD volume never becomes part of a portable ID.
fn identity(platform: Platform, uri: &str, fallback: &str) -> String {
    crate::library::path_in_tree(uri).map(|path| format!("{}/{}", platform.dir_name().to_ascii_lowercase(), path.to_lowercase()))
        .unwrap_or_else(|| fallback.to_owned())
}
pub fn game_id(platform: Platform, uri: &str) -> String {
    identity(platform, uri, &crate::library::game_key(uri))
}

impl Data {
    pub fn hidden(&self, cart: &Cart, keys: &BTreeMap<String, String>) -> bool {
        let uri = cart.rom.to_string_lossy();
        self.hidden_systems.contains(&cart.platform.dir_name().to_ascii_lowercase())
            || self.hidden_games.contains(uri.as_ref())
            || self.hidden_games.contains(&identity(cart.platform, uri.as_ref(),
                keys.get(uri.as_ref()).map(String::as_str).unwrap_or(uri.as_ref())))
    }
    pub fn collection(&self, slot: usize) -> Option<&Collection> {
        self.collections.iter().find(|c| c.slot == slot)
    }
    pub fn visible_collections(&self) -> impl Iterator<Item = &Collection> {
        self.collections.iter().filter(|c| !self.hidden_collections.contains(&c.id))
    }
    pub fn racks(&self, systems: &[&[Cart]]) -> Vec<Vec<Cart>> {
        let mut racks = vec![Vec::new(); MAX_COLLECTIONS];
        if self.collections.is_empty() { return racks; }
        let keys = crate::library::LIBRARY.lock().unwrap_or_else(|e| e.into_inner()).keys.clone();
        let mut by_name = HashMap::new();
        for cart in systems.iter().flat_map(|items| items.iter()) {
            let uri = cart.rom.to_string_lossy();
            by_name.entry(identity(cart.platform, uri.as_ref(),
                keys.get(uri.as_ref()).map(String::as_str).unwrap_or(uri.as_ref()))).or_insert(cart);
        }
        // Hidden collections too (beta18): Shelves' edit mode shows them,
        // see-through, with their carts, not as empty. The carousel still
        // goes only through the visible ones.
        for collection in &self.collections {
            if collection.slot >= racks.len() { continue; }
            let mut seen = HashSet::new();
            let mut carts: Vec<Cart> = collection.games.iter()
                .filter_map(|key| by_name.get(key).copied())
                .filter(|cart| seen.insert(cart.rom.clone()))
                .cloned().collect();
            carts.sort_by_cached_key(|cart| (slot_store::sort_key(cart.navigation_title()), cart.platform as u8));
            if let Some(order) = &collection.game_order {
                let ranks: HashMap<_,_> = order.iter().enumerate().map(|(i,k)|(k.as_str(),i)).collect();
                carts.sort_by_cached_key(|cart| {
                    let uri = cart.rom.to_string_lossy();
                    let key = identity(cart.platform, uri.as_ref(),
                        keys.get(uri.as_ref()).map(String::as_str).unwrap_or(uri.as_ref()));
                    ranks.get(key.as_str()).copied().unwrap_or(usize::MAX)
                });
            }
            racks[collection.slot] = carts;
        }
        racks
    }
}

fn field<'a>(cmd: &'a Value, key: &str) -> io::Result<&'a str> {
    cmd.get(key).and_then(Value::as_str).filter(|v| !v.is_empty())
        .ok_or_else(|| io::Error::other(format!("Missing {key}")))
}
fn name(cmd: &Value) -> io::Result<String> {
    let name = field(cmd, "name")?.trim().to_owned();
    if name.is_empty() || name.chars().count() > 32 || name.chars().any(char::is_control) {
        return Err(io::Error::other("Use a name of 1–32 characters"));
    }
    Ok(name)
}
fn set(set: &mut BTreeSet<String>, key: &str, enabled: bool) {
    if enabled { set.insert(key.to_owned()); } else { set.remove(key); }
}

// Validate the entire batch before touching metadata; callers persist one
// scope once, not one write and one library refresh per selected cartridge.
fn game_keys(cmd: &Value, required: bool) -> io::Result<Vec<String>> {
    let raw = match cmd.get("keys") {
        Some(value) => {
            let array = value.as_array().ok_or_else(||io::Error::other("Invalid game keys"))?;
            if array.len() > 4096 { return Err(io::Error::other("Too many games")); }
            array.iter().map(|v|v.as_str().ok_or_else(||io::Error::other("Invalid game key")))
                .collect::<io::Result<Vec<_>>>()?
        }
        None => cmd.get("key").map(|v|v.as_str().ok_or_else(||io::Error::other("Invalid game key")))
            .transpose()?.into_iter().collect(),
    };
    if required && raw.is_empty() { return Err(io::Error::other("Missing game keys")); }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for key in raw {
        if key.is_empty() || key.len() > 4096 { return Err(io::Error::other("Invalid game key")); }
        if seen.insert(key) { out.push(key.to_owned()); }
    }
    Ok(out)
}

impl Collection {
    fn set_members(&mut self, keys: &[String], enabled: bool) {
        for key in keys {
            if enabled {
                if self.games.insert(key.clone()) {
                    if let Some(order) = &mut self.game_order { order.push(key.clone()); }
                }
            } else {
                self.games.remove(key);
                if let Some(order) = &mut self.game_order { order.retain(|k| k != key); }
            }
        }
    }

    fn reorder_visible(&mut self, visible: Vec<String>) -> io::Result<()> {
        if visible.iter().any(|key| !self.games.contains(key)) {
            return Err(io::Error::other("Unknown collection member"));
        }
        // Preserve the positions of missing/hidden IDs, while putting the
        // visible subsequence in the requested order. Old JSON without an
        // order still opens alphabetically until the first explicit reorder.
        let mut seen = HashSet::new();
        let mut order: Vec<String> = self.game_order.as_deref().unwrap_or(&[]).iter()
            .filter(|key|self.games.contains(*key) && seen.insert((*key).clone())).cloned().collect();
        order.extend(self.games.iter().filter(|key|seen.insert((*key).clone())).cloned());
        let keys: HashSet<&str> = visible.iter().map(String::as_str).collect();
        let mut reordered = visible.iter();
        for key in &mut order {
            if keys.contains(key.as_str()) {
                *key = reordered.next().expect("validated visible permutation").clone();
            }
        }
        self.game_order = Some(order);
        Ok(())
    }
}

/// slot.'s own order of the systems (Siham 2026-12-10), the shelves' and
/// Settings > Systems': each maker's newest first, Nintendo's Game Boys and
/// home consoles, Sega's, SNK's, the arcade, NEC's, then Atari, Bandai, the Pokemon
/// mini, PICO-8, Android.
pub const DEFAULT_SYSTEMS: [Platform; Platform::ALL.len()] = [
    Platform::Gba, Platform::Gbc, Platform::Gb, Platform::N64, Platform::Snes, Platform::Nes,
    Platform::Sega32x, Platform::Md, Platform::Sms, Platform::Gg, Platform::Ngp, Platform::NeoGeo,
    Platform::Arcade, Platform::Pce, Platform::Lynx, Platform::Ws, Platform::Pokemini, Platform::Pico8,
    Platform::Android,
];

/// Every system, saved order first then slot.'s own, with `shown` put in
/// its new order on the places they held.
pub fn reorder_systems(saved: &[String], shown: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut all: Vec<String> = saved.iter().filter(|k| Platform::parse(k).is_some())
        .chain(DEFAULT_SYSTEMS.iter().map(|p| p.dir_name().to_ascii_lowercase()).collect::<Vec<_>>().iter())
        .filter(|k| seen.insert((*k).clone())).cloned().collect();
    let wanted: HashSet<&str> = shown.iter().map(String::as_str).collect();
    let mut next = shown.iter().filter(|k| seen.contains(*k));
    for key in &mut all {
        if wanted.contains(key.as_str()) { if let Some(new) = next.next() { *key = new.clone(); } }
    }
    all
}

/// `category`'s list in `to` becomes `from`'s (the systems' order goes
/// with the hidden systems).
fn copy_category(to: &mut Data, from: &Data, category: &str) -> io::Result<()> {
    match category {
        "collections" => to.collections = from.collections.clone(),
        "hidden_games" => to.hidden_games = from.hidden_games.clone(),
        "hidden_systems" => {
            to.hidden_systems = from.hidden_systems.clone();
            to.system_order = from.system_order.clone();
        }
        "hidden_collections" => to.hidden_collections = from.hidden_collections.clone(),
        _ => return Err(io::Error::other("Unknown category")),
    }
    Ok(())
}

/// `from`'s list added to `to`'s: hidden ones together; collections
/// together, one of the same id or name taking the other's games too, the
/// rest in free places while there are places (MAX_COLLECTIONS at most).
fn combine_category(to: &mut Data, from: &Data, category: &str) -> io::Result<()> {
    match category {
        "collections" => {
            for theirs in &from.collections {
                if let Some(ours) = to.collections.iter_mut()
                    .find(|c| c.id == theirs.id || c.name.eq_ignore_ascii_case(&theirs.name)) {
                    ours.games.extend(theirs.games.iter().cloned());
                    if let Some(order) = ours.game_order.as_mut() {
                        for game in theirs.game_order.iter().flatten() {
                            if !order.contains(game) { order.push(game.clone()); }
                        }
                    }
                    continue;
                }
                let used: HashSet<usize> = to.collections.iter().map(|c| c.slot).collect();
                let Some(slot) = (0..MAX_COLLECTIONS).find(|slot| !used.contains(slot)) else { break };
                to.collections.push(Collection { slot, ..theirs.clone() });
            }
        }
        "hidden_games" => to.hidden_games.extend(from.hidden_games.iter().cloned()),
        "hidden_systems" => {
            to.hidden_systems.extend(from.hidden_systems.iter().cloned());
            if to.system_order.is_empty() { to.system_order = from.system_order.clone(); }
        }
        "hidden_collections" => to.hidden_collections.extend(from.hidden_collections.iter().cloned()),
        _ => return Err(io::Error::other("Unknown category")),
    }
    Ok(())
}

/// For a switch of `category` to Shared (`to_shared`) or Local: whether the
/// list switched to is empty, and whether it differs from the one left.
pub fn scope_lists(root: &Path, category: &str, to_shared: bool) -> (bool, bool, bool) {
    let shared: Data = read(root, SHARED).unwrap_or_default();
    let local: Data = read(root, LOCAL).unwrap_or_default();
    let (to, from) = if to_shared { (&shared, &local) } else { (&local, &shared) };
    let parts = |d: &Data| -> (bool, String) {
        match category {
            "collections" => (d.collections.is_empty(), serde_json::to_string(&d.collections).unwrap_or_default()),
            "hidden_games" => (d.hidden_games.is_empty(), serde_json::to_string(&d.hidden_games).unwrap_or_default()),
            "hidden_systems" => (d.hidden_systems.is_empty(), serde_json::to_string(&d.hidden_systems).unwrap_or_default()),
            _ => (d.hidden_collections.is_empty(), serde_json::to_string(&d.hidden_collections).unwrap_or_default()),
        }
    };
    let ((to_empty, to_text), (from_empty, from_text)) = (parts(to), parts(from));
    (to_empty, from_empty, to_text != from_text)
}

fn mutate(shared: &mut Data, local: &mut Data, scopes: &mut Scopes, cmd: &Value) -> io::Result<()> {
    let action = field(cmd, "action")?;
    let enabled = cmd.get("enabled").and_then(Value::as_bool).unwrap_or(true);
    match action {
        "scope" => {
            let category = field(cmd, "category")?;
            // What the list switched to starts from (beta21.5, Siham's
            // choice 1): nothing (the list kept there), a copy of the one
            // left, or both together. The list left is never touched.
            let carry = cmd.get("carry").and_then(Value::as_str).unwrap_or("none");
            let (to, from) = if enabled { (&mut *shared, &*local) } else { (&mut *local, &*shared) };
            match carry {
                "none" => {}
                "copy" => copy_category(to, from, category)?,
                "combine" => combine_category(to, from, category)?,
                _ => return Err(io::Error::other("Unknown carry")),
            }
            match category {
                "collections" => scopes.collections = enabled,
                "hidden_games" => scopes.hidden_games = enabled,
                "hidden_systems" => scopes.hidden_systems = enabled,
                "hidden_collections" => scopes.hidden_collections = enabled,
                _ => return Err(io::Error::other("Unknown category")),
            }
        }
        "hide_game" => {
            let keys = game_keys(cmd, true)?;
            let data = if scopes.hidden_games { shared } else { local };
            for key in keys { set(&mut data.hidden_games, &key, enabled); }
        }
        // Every hidden game and system shown again at once: the way back
        // when everything is hidden and no cart is left to hold SELECT on
        // (Reddit, 2026-12-18).
        "show_all" => {
            let games = if scopes.hidden_games { &mut *shared } else { &mut *local };
            games.hidden_games.clear();
            let systems = if scopes.hidden_systems { &mut *shared } else { &mut *local };
            systems.hidden_systems.clear();
        }
        "hide_system" => {
            let key = field(cmd, "key")?;
            let platform = Platform::parse(key).ok_or_else(|| io::Error::other("Unknown system"))?;
            let data = if scopes.hidden_systems { shared } else { local };
            set(&mut data.hidden_systems, &platform.dir_name().to_ascii_lowercase(), enabled);
        }
        // The systems shown, in their new order; the others keep their
        // places around them (beta17.1).
        "order_systems" => {
            let shown: Vec<String> = game_keys(cmd, true)?.iter()
                .map(|key| Platform::parse(key).map(|p| p.dir_name().to_ascii_lowercase()))
                .collect::<Option<_>>().ok_or_else(|| io::Error::other("Unknown system"))?;
            let data = if scopes.hidden_systems { shared } else { local };
            data.system_order = reorder_systems(&data.system_order, &shown);
        }
        "hide_collection" => {
            let id = field(cmd, "id")?;
            if id.len() > 80 { return Err(io::Error::other("Invalid collection")); }
            let data = if scopes.hidden_collections { shared } else { local };
            set(&mut data.hidden_collections, id, enabled);
        }
        "create" | "rename" | "delete" | "move" | "membership" | "order_games" | "alphabetical" | "wallpaper" | "order_collections" => {
            let data = if scopes.collections { shared } else { local };
            let id = field(cmd, "id")?;
            if id.len() > 80 || id.chars().any(char::is_control) { return Err(io::Error::other("Invalid collection")); }
            if action == "create" {
                let name = name(cmd)?;
                if data.collections.iter().any(|c| c.id == id) { return Err(io::Error::other("Collection exists")); }
                if data.collections.iter().any(|c| c.name.eq_ignore_ascii_case(&name)) {
                    return Err(io::Error::other("A collection already has that name"));
                }
                let slot = (0..MAX_COLLECTIONS).find(|&slot| !data.collections.iter().any(|c| c.slot == slot))
                    .ok_or_else(|| io::Error::other("Collection limit reached"))?;
                let mut collection = Collection { id: id.into(), name, slot, ..Collection::default() };
                collection.set_members(&game_keys(cmd, false)?, true);
                data.collections.push(collection);
            } else {
                let index = data.collections.iter().position(|c| c.id == id)
                    .ok_or_else(|| io::Error::other("Collection not found"))?;
                match action {
                    "rename" => {
                        let name = name(cmd)?;
                        if data.collections.iter().enumerate().any(|(i,c)| i != index && c.name.eq_ignore_ascii_case(&name)) {
                            return Err(io::Error::other("A collection already has that name"));
                        }
                        data.collections[index].name = name;
                    }
                    "delete" => { data.collections.remove(index); }
                    "move" => {
                        let next = if cmd.get("direction").and_then(Value::as_i64) == Some(-1) {
                            index.saturating_sub(1)
                        } else { (index + 1).min(data.collections.len() - 1) };
                        data.collections.swap(index, next);
                    }
                    "membership" => {
                        let keys = game_keys(cmd, true)?;
                        data.collections[index].set_members(&keys, enabled);
                        // As in the original: taking out its last game
                        // deletes the collection, it doesn't linger unseen.
                        if !enabled && data.collections[index].games.is_empty() {
                            data.collections.remove(index);
                        }
                    }
                    "order_games" => data.collections[index].reorder_visible(game_keys(cmd, true)?)?,
                    "alphabetical" => data.collections[index].game_order = None,
                    "wallpaper" => {
                        use crate::settings::WallpaperPick as W;
                        let pick=match field(cmd,"mode")? {
                            "general"=>None,"none"=>Some(W::None),"slot"=>Some(W::Slot),
                            "file"=>{
                                let file=field(cmd,"file")?;
                                if file.len()>255 || file.contains('/') || file.contains('\\') || file.starts_with('.')
                                    || !file.to_ascii_lowercase().ends_with(".png") {
                                    return Err(io::Error::other("Invalid wallpaper"));
                                }
                                Some(W::File(file.into()))
                            }
                            _=>return Err(io::Error::other("Unknown wallpaper")),
                        };
                        data.collections[index].wallpaper=pick;
                    }
                    "order_collections" => {
                        let order=game_keys(cmd,true)?;
                        let known:HashSet<_>=data.collections.iter().map(|c|c.id.as_str()).collect();
                        if order.iter().any(|id|!known.contains(id.as_str())) {
                            return Err(io::Error::other("Unknown collection"));
                        }
                        let wanted:HashSet<_>=order.iter().map(String::as_str).collect();
                        let replacements:Vec<_>=order.iter().filter_map(|id|data.collections.iter().find(|c|&c.id==id).cloned()).collect();
                        let mut replacements=replacements.into_iter();
                        for c in &mut data.collections {
                            if wanted.contains(c.id.as_str()) {*c=replacements.next().unwrap();}
                        }
                    }
                    _ => unreachable!(),
                }
            }
        }
        _ => return Err(io::Error::other("Unknown organizer action")),
    }
    Ok(())
}

/// Only explicit UI requests access the catalog and disk. GL consumes a
/// bounded snapshot when a library revision changes, not on every frame.
pub fn request(root: &Path, raw: &str) -> io::Result<Value> {
    let _guard = EDIT.lock().unwrap_or_else(|e| e.into_inner());
    let cmd: Value = serde_json::from_str(raw).map_err(io::Error::other)?;
    let mut shared: Data = read(root, SHARED)?;
    let mut local: Data = read(root, LOCAL)?;
    let mut scopes: Scopes = read(root, SCOPES)?;
    // The places the shelves show, so that a new one takes none of them.
    seat(&mut shared.collections);
    seat(&mut local.collections);
    let before = (shared.clone(), local.clone(), scopes.clone());
    let action=field(&cmd,"action")?;
    let favorites_changed=if action=="favorite_games" {
        crate::favorites::set_many(root,&game_keys(&cmd,true)?,cmd.get("enabled").and_then(Value::as_bool).unwrap_or(true))?
    } else {
        if action!="snapshot"{mutate(&mut shared,&mut local,&mut scopes,&cmd)?;}
        false
    };
    let shared_changed = shared != before.0;
    let local_changed = local != before.1;
    let scope_changed = scopes != before.2;
    // Each command edits exactly one scope or the selector itself.
    if shared_changed { write(root, SHARED, &shared)?; }
    if local_changed { write(root, LOCAL, &local)?; }
    if scope_changed { write(root, SCOPES, &scopes)?; }
    let view = effective(&shared, &local, &scopes);
    let mut result = json!({"data": view, "scopes": scopes,
        "changed": shared_changed || local_changed || scope_changed || favorites_changed, "sharedChanged": shared_changed || favorites_changed});
    if cmd.get("catalog").and_then(Value::as_bool) == Some(true) {
        let library = crate::library::LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
        let games: Vec<Value> = library.entries.iter().flat_map(|e| e.iter()).filter_map(|entry| {
            let platform = Platform::parse(&entry.platform)?;
            let key = identity(platform, &entry.uri, library.keys.get(&entry.uri).unwrap_or(&entry.uri));
            let title = if !entry.display_title.is_empty() { &entry.display_title } else { &entry.title };
            Some(json!({"key": key, "title": title, "system": platform.dir_name().to_ascii_lowercase(),
                "systemName": platform.name()}))
        }).collect();
        result["games"] = json!(games);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scopes_are_independent_and_hiding_is_not_removal() {
        let (mut shared, mut local, mut scopes) = (Data::default(), Data::default(), Scopes::default());
        let mut apply = |cmd: Value| mutate(&mut shared, &mut local, &mut scopes, &cmd).unwrap();
        apply(json!({"action":"create","id":"one","name":"Pokemon","key":"gba/emerald.gba"}));
        apply(json!({"action":"hide_game","key":"gba/emerald.gba"}));
        drop(apply);
        assert!(local.hidden_games.contains("gba/emerald.gba"));
        assert!(shared.collections[0].games.contains("gba/emerald.gba"));
        assert!(shared.hidden_games.is_empty());
        mutate(&mut shared,&mut local,&mut scopes,&json!({"action":"scope","category":"hidden_games","enabled":true})).unwrap();
        assert!(effective(&shared,&local,&scopes).hidden_games.is_empty());
        mutate(&mut shared,&mut local,&mut scopes,&json!({"action":"scope","category":"hidden_games","enabled":false})).unwrap();
        assert!(effective(&shared,&local,&scopes).hidden_games.contains("gba/emerald.gba"));
        mutate(&mut shared,&mut local,&mut scopes,&json!({"action":"hide_game","key":"gba/emerald.gba","enabled":false})).unwrap();
        assert!(effective(&shared,&local,&scopes).hidden_games.is_empty());
        assert_eq!(shared.collections[0].games.len(),1);
    }
    #[test]
    fn everything_hidden_comes_back_at_once() {
        let (mut shared, mut local, mut scopes) = (Data::default(), Data::default(), Scopes::default());
        let mut apply = |cmd: Value| mutate(&mut shared, &mut local, &mut scopes, &cmd).unwrap();
        apply(json!({"action":"create","id":"one","name":"Pokemon","key":"gba/emerald.gba"}));
        apply(json!({"action":"hide_game","key":"gba/emerald.gba"}));
        apply(json!({"action":"hide_system","key":"gb"}));
        apply(json!({"action":"show_all"}));
        drop(apply);
        let now = effective(&shared, &local, &scopes);
        assert!(now.hidden_games.is_empty() && now.hidden_systems.is_empty());
        // Collections are not touched.
        assert!(shared.collections[0].games.contains("gba/emerald.gba"));
    }
    #[test]
    fn portable_identity_and_visibility_preserve_duplicate_filenames() {
        let a = "content://com.android.externalstorage.documents/tree/primary%3ARoms/document/primary%3ARoms%2FGBA%2FA%2Fx.gba";
        let b = "content://com.android.externalstorage.documents/tree/ABCD%3ARoms/document/ABCD%3ARoms%2FGBA%2FA%2Fx.gba";
        let c = "content://com.android.externalstorage.documents/tree/ABCD%3ARoms/document/ABCD%3ARoms%2FGBA%2FB%2Fx.gba";
        let key = identity(Platform::Gba,a,"fallback");
        assert_eq!(key,identity(Platform::Gba,b,"other"));
        assert_ne!(key,identity(Platform::Gba,c,"fallback"));
        let entries: Vec<crate::library::RomEntry> = [b,c].into_iter().map(|uri| {
            serde_json::from_value(json!({"title":"X","filename":"x.gba","platform":Platform::Gba.dir_name(),"uri":uri})).unwrap()
        }).collect();
        let grouped = crate::library::carts_by_platform(&entries);
        let carts = &grouped[Platform::Gba as usize];
        assert_eq!(carts.len(),2);
        let keys = crate::library::game_keys(&entries);
        let mut view = Data::default();
        view.hidden_games.insert(key.clone());
        assert_eq!(carts.iter().filter(|cart| view.hidden(cart,&keys)).count(),1);
        view.collections.push(Collection { id:"a".into(),slot:0,name:"A".into(),
            games:[key.clone(),identity(Platform::Gba,c,"fallback")].into_iter().collect(),
            game_order:None,wallpaper:None });
        let visible: Vec<Cart> = carts.iter().filter(|cart| !view.hidden(cart,&keys)).cloned().collect();
        assert_eq!(view.racks(&[visible.as_slice()])[0].len(),1);
        assert_eq!(view.collections[0].games.len(),2);
        view.hidden_systems.insert(Platform::Gba.dir_name().to_ascii_lowercase());
        assert!(carts.iter().all(|cart| view.hidden(cart,&keys)));
    }

    #[test]
    fn legacy_json_batch_edits_and_custom_order_preserve_unavailable_ids() {
        let mut shared: Data = serde_json::from_value(json!({"collections":[{
            "id":"a","slot":0,"name":"A","games":["gb/a","gb/b","gba/missing"]
        }]})).unwrap();
        let mut local = Data::default();
        let mut scopes = Scopes::default();
        assert_eq!(shared.collections[0].game_order,None);
        assert!(mutate(&mut shared,&mut local,&mut scopes,&json!({
            "action":"membership","id":"a","keys":["snes/c",""]
        })).is_err());
        assert_eq!(shared.collections[0].games.len(),3);
        for cmd in [
            json!({"action":"membership","id":"a","keys":["snes/c","snes/c","md/d"]}),
            json!({"action":"order_games","id":"a","keys":["md/d","gb/b","gb/a","snes/c"]}),
            json!({"action":"hide_game","keys":["gb/b","snes/c"]}),
            json!({"action":"membership","id":"a","keys":["nes/e"]}),
        ] { mutate(&mut shared,&mut local,&mut scopes,&cmd).unwrap(); }
        let c = &shared.collections[0];
        let order = c.game_order.as_ref().unwrap();
        assert!(order.iter().any(|key|key=="gba/missing"));
        assert_eq!(order.iter().filter(|key|key.as_str()!="gba/missing").map(String::as_str).collect::<Vec<_>>(),
            vec!["md/d","gb/b","gb/a","snes/c","nes/e"]);
        assert!(local.hidden_games.contains("gb/b"));
        assert!(c.games.contains("gb/b"));
        let saved = serde_json::to_string(&shared).unwrap();
        assert_eq!(serde_json::from_str::<Data>(&saved).unwrap(),shared);
        mutate(&mut shared,&mut local,&mut scopes,&json!({"action":"alphabetical","id":"a"})).unwrap();
        assert_eq!(shared.collections[0].game_order,None);
        assert_eq!(shared.collections[0].games.len(),6);
    }
    #[test]
    fn wallpaper_follows_collection_id() {
        let (mut shared,mut local,mut scopes)=(Data::default(),Data::default(),Scopes::default());
        for command in [
            json!({"action":"create","id":"a","name":"A"}),
            json!({"action":"create","id":"b","name":"B"}),
            json!({"action":"wallpaper","id":"a","mode":"file","file":"Pokemon.png"}),
            json!({"action":"rename","id":"a","name":"New A"}),
            json!({"action":"order_collections","id":"a","keys":["b","a"]}),
        ] {mutate(&mut shared,&mut local,&mut scopes,&command).unwrap();}
        assert_eq!(shared.collections[1].id,"a");
        assert_eq!(shared.collections[1].wallpaper,Some(crate::settings::WallpaperPick::File("Pokemon.png".into())));
        // The retired Shelf Mode is refused, and an old file that still has
        // it opens as before.
        assert!(mutate(&mut shared,&mut local,&mut scopes,&json!({"action":"shelf_mode","mode":"collections"})).is_err());
        let old:Data=serde_json::from_str(r#"{"collections":[],"shelf_mode":"collections"}"#).unwrap();
        assert!(old.collections.is_empty());
        assert!(mutate(&mut shared,&mut local,&mut scopes,&json!({"action":"wallpaper","id":"a","mode":"file","file":"../bad.png"})).is_err());
    }
    #[test]
    fn taking_out_the_last_game_deletes_the_collection() {
        let (mut shared,mut local,mut scopes)=(Data::default(),Data::default(),Scopes::default());
        for cmd in [
            json!({"action":"create","id":"a","name":"A","keys":["gb/a.gb","gb/b.gb"]}),
            json!({"action":"membership","id":"a","keys":["gb/a.gb"],"enabled":false}),
        ] {mutate(&mut shared,&mut local,&mut scopes,&cmd).unwrap();}
        assert_eq!(shared.collections.len(),1);
        mutate(&mut shared,&mut local,&mut scopes,&json!({"action":"membership","id":"a","keys":["gb/b.gb"],"enabled":false})).unwrap();
        assert!(shared.collections.is_empty());
        // A new, still empty collection is kept: only taking out the last game deletes.
        mutate(&mut shared,&mut local,&mut scopes,&json!({"action":"create","id":"b","name":"B"})).unwrap();
        assert_eq!(shared.collections.len(),1);
    }
    #[test]
    fn twenty_four_collections_fit_and_the_next_one_says_so() {
        let (mut shared, mut local, mut scopes) = (Data::default(), Data::default(), Scopes::default());
        let mut create = |n: usize| mutate(&mut shared, &mut local, &mut scopes,
            &json!({"action":"create","id":format!("c{n}"),"name":format!("Genre {n}"),"key":"gb/a.gb"}));
        for n in 0..24 { create(n).unwrap(); }
        assert!(create(24).unwrap_err().to_string().contains("limit"));
        let view = effective(&shared, &local, &scopes);
        assert_eq!((view.collections.len(), view.racks(&[]).len()), (24, 24));
        assert_eq!(view.collection(23).unwrap().name, "Genre 23");
    }
    #[test]
    fn collections_written_by_hand_past_the_last_place_or_twice_on_one_still_show() {
        let root = std::env::temp_dir().join(format!("slot-organizer-seats-{}", std::process::id()));
        std::fs::create_dir_all(root.join("Config")).unwrap();
        let file = root.join("Config/library-organizer.json");
        let written = json!({"collections":[
            {"id":"far","slot":40,"name":"Far","games":["gb/a.gb"]},
            {"id":"one","slot":0,"name":"One"}, {"id":"two","slot":0,"name":"Two"}, {"id":"three","slot":2,"name":"Three"}]});
        std::fs::write(&file, written.to_string()).unwrap();
        let places = |data: &Data| data.collections.iter().map(|c| (c.name.clone(), c.slot)).collect::<Vec<_>>();
        let shown = [("Far".to_owned(), 1), ("One".into(), 0), ("Two".into(), 3), ("Three".into(), 2)];
        assert_eq!(places(&load(Some(&root))), shown);
        // Looking changes nothing in the file; a new one takes none of their places.
        request(&root, r#"{"action":"snapshot"}"#).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), written.to_string());
        request(&root, r#"{"action":"create","id":"new","name":"New"}"#).unwrap();
        let after = places(&load(Some(&root)));
        assert_eq!(after[..4], shown);
        assert_eq!(after[4], ("New".to_owned(), 4));
        // Past 24, the rest stays in the file, whatever is changed.
        let many: Vec<Value> = (0..30).map(|n| json!({"id":format!("c{n}"),"slot":n,"name":format!("N{n}")})).collect();
        std::fs::write(&file, json!({"collections":many}).to_string()).unwrap();
        request(&root, r#"{"action":"rename","id":"c0","name":"First"}"#).unwrap();
        assert_eq!(load(Some(&root)).collections.len(), 24);
        let kept: Data = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!((kept.collections.len(), kept.collections[29].slot), (30, 29));
        std::fs::remove_dir_all(&root).unwrap();
    }
    #[test]
    fn reorder_and_rename_keep_slots_and_memberships() {
        let (mut shared, mut local, mut scopes) = (Data::default(), Data::default(), Scopes::default());
        for cmd in [
            json!({"action":"create","id":"a","name":"A","key":"gb/a.gb"}),
            json!({"action":"create","id":"b","name":"B"}),
            json!({"action":"rename","id":"a","name":"Renamed"}),
            json!({"action":"move","id":"a","direction":1}),
            json!({"action":"hide_collection","id":"a"}),
        ] { mutate(&mut shared,&mut local,&mut scopes,&cmd).unwrap(); }
        let view = effective(&shared,&local,&scopes);
        assert_eq!(view.collections[0].id,"b");
        assert_eq!(view.collection(0).unwrap().name,"Renamed");
        assert!(view.collection(0).unwrap().games.contains("gb/a.gb"));
        assert_eq!(view.visible_collections().count(),1);
        mutate(&mut shared,&mut local,&mut scopes,&json!({"action":"delete","id":"a"})).unwrap();
        assert_eq!(shared.collections.len(),1);
    }

    #[test]
    fn a_switch_starts_the_list_from_the_one_left_when_asked() {
        let (mut shared, mut local, mut scopes) = (Data::default(), Data::default(), Scopes::default());
        shared.collections.push(Collection { id: "a".into(), slot: 0, name: "RPG".into(),
            games: ["gba/golden sun.gba".to_owned()].into(), ..Default::default() });
        shared.hidden_games.insert("gb/tetris.gb".into());
        // Collections to Local, copied: this handheld starts from the shared ones.
        mutate(&mut shared, &mut local, &mut scopes,
            &json!({"action":"scope","category":"collections","enabled":false,"carry":"copy"})).unwrap();
        assert!(!scopes.collections);
        assert_eq!(local.collections, shared.collections);
        // Hidden games to Shared, combined: both together, the local list kept.
        local.hidden_games.insert("nes/zelda.nes".into());
        mutate(&mut shared, &mut local, &mut scopes,
            &json!({"action":"scope","category":"hidden_games","enabled":true,"carry":"combine"})).unwrap();
        assert!(scopes.hidden_games);
        assert_eq!(shared.hidden_games.len(), 2);
        assert_eq!(local.hidden_games.len(), 1);
        // A collection of the same name takes the other's games.
        local.collections[0].games.insert("gba/mother 3.gba".into());
        shared.collections[0].id = "b".into();
        mutate(&mut shared, &mut local, &mut scopes,
            &json!({"action":"scope","category":"collections","enabled":true,"carry":"combine"})).unwrap();
        assert_eq!(shared.collections.len(), 1);
        assert_eq!(shared.collections[0].games.len(), 2);
        // Nothing carried: the list switched to stays as it was.
        let before = local.clone();
        mutate(&mut shared, &mut local, &mut scopes,
            &json!({"action":"scope","category":"collections","enabled":false})).unwrap();
        assert_eq!(local, before);
    }
}