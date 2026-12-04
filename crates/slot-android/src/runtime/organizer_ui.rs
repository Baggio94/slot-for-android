//! Collections & Visibility as slot.'s own pages (beta15), drawn like the
//! Controls pages. Every change still goes through the organizer worker
//! (`native_edit`); only the name entry (Android's keyboard) and the long,
//! searchable game lists stay Android pages.
use super::*;
use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum OrgPage {
    Home,
    Collections,
    Collection(String),
    Wallpaper(String),
    /// Settings > Interface > Wallpapers > Collections (beta16): each
    /// collection and the wallpaper its shelf shows.
    CollectionWallpapers,
    HiddenSystems,
    HiddenCollections,
    /// Library > slot. Folder (beta16): where it is, and which lists it
    /// keeps for every handheld (once Collections' Library Preferences).
    Folder,
    /// A system's tile on Shelves (X).
    System(String),
    /// Menu > RetroAchievements (beta15): the account, its notices and a
    /// way to its full dashboard.
    Ra,
    /// A change that asks first (delete, storage switch).
    Confirm { title: String, text: String, button: &'static str, command: Value, notice: String },
    /// A list switched to Shared or Local while both have their own: which
    /// one to keep (beta21.5).
    ScopeChoice { category: &'static str, name: &'static str, to_shared: bool },
}

#[derive(Clone, Debug)]
enum Act {
    Open(OrgPage),
    /// One of Android's pages: the long game lists, searchable.
    Android(Value),
    /// The worker applies it; `notice` says it is done.
    Command(Value, String),
    /// Android's keyboard for a name: a new collection (None) or a rename.
    Name(Option<(String, String)>),
    /// One of Android's RetroAchievements windows (sign in, dashboard).
    RaWindow,
    /// Android's slot. folder choice (internal storage, SD card, none).
    FolderPlace,
    /// A list kept in the slot. folder for every handheld (Shared) or on
    /// this one (Local), switched at once with ← → or A (beta16.1).
    Scope(&'static str, &'static str, bool),
    /// The switch made, the list switched to starting from nothing more,
    /// a copy of the one left, or both ("none", "copy", "combine").
    ScopeTo(&'static str, &'static str, bool, &'static str),
    /// A RetroAchievements notice turned on or off: its Android action and key.
    RaToggle(i32, &'static str),
    Back,
    Nothing,
}

pub(super) struct OrgRow { pub label: String, pub value: String, pub lit: bool, act: Act }

fn row(label: impl Into<String>, value: impl Into<String>, act: Act) -> OrgRow {
    OrgRow { label: label.into(), value: value.into(), lit: true, act }
}

fn count(n: usize) -> String { n.to_string() }
fn games(n: usize) -> String { if n == 1 { "1 game".into() } else { format!("{n} games") } }

/// What Android last said about RetroAchievements (every 2 s, and at once
/// after a change): the account, its state and the notices' switches.
#[derive(Clone, Default, Debug, serde::Deserialize)]
#[serde(default)]
pub(crate) struct RaPage {
    pub user: String,
    pub status: String,
    pub launch: bool,
    pub progress: bool,
    pub challenges: bool,
}
pub(crate) static RA_PAGE: std::sync::Mutex<Option<RaPage>> = std::sync::Mutex::new(None);

fn on_off(on: bool) -> &'static str { if on { "ON" } else { "OFF" } }

/// The slot. folder's place; on a narrow screen (the RG Rotate) Internal
/// Storage reads Internal, as Library's value did.
fn place_name(place: u8, narrow: bool) -> &'static str {
    match place { 1 if narrow => "Internal", 1 => "Internal Storage", 2 => "SD Card", _ => "None" }
}

/// A list's row label; Hidden Collections is shortened where its value
/// would not fit beside it (the RG Rotate).
fn scope_label(name: &'static str, narrow: bool) -> &'static str {
    if narrow && name == "Hidden Collections" { "Hid. Collections" } else { name }
}

const CATEGORIES: [(&str, &str); 4] = [
    ("collections", "Collections"), ("hidden_games", "Hidden Games"),
    ("hidden_systems", "Hidden Systems"), ("hidden_collections", "Hidden Collections"),
];

impl Engine {
    fn org_root() -> Option<std::path::PathBuf> {
        PATHS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(root, _)| root.clone())
    }

    /// Open Collections & Visibility at `page`; B on its first page goes
    /// back to `from`.
    pub(super) fn open_organizer_page(&mut self, page: OrgPage, from: ShelfOverlay) {
        self.org_stack.clear();
        self.org_return = from;
        self.org_page = page;
        self.org_refresh();
        self.overlay = ShelfOverlay::Organizer { row: 0 };
        self.menu_opened = Instant::now();
    }

    /// What some pages read from disk, once on opening them and after a
    /// change: the storage of each category and the wallpaper files.
    pub(super) fn org_refresh(&mut self) {
        let Some(root) = Self::org_root() else { return };
        match self.org_page {
            OrgPage::Folder => self.org_scopes = Some(crate::organizer::scopes(&root)),
            OrgPage::Wallpaper(_) => self.org_wallpapers = crate::wallpaper::list(&root),
            _ => {}
        }
    }

    fn org_go(&mut self, page: OrgPage) {
        let row = match self.overlay { ShelfOverlay::Organizer { row } => row, _ => 0 };
        self.org_stack.push((std::mem::replace(&mut self.org_page, page), row));
        self.org_refresh();
        self.overlay = ShelfOverlay::Organizer { row: 0 };
    }

    fn org_back(&mut self) {
        match self.org_stack.pop() {
            Some((page, row)) => {
                self.org_page = page;
                self.org_refresh();
                self.overlay = ShelfOverlay::Organizer { row };
            }
            None => self.overlay = self.org_return,
        }
    }

    fn org_collection(&self, id: &str) -> Option<&crate::organizer::Collection> {
        self.organization.collections.iter().find(|c| c.id == id)
    }

    pub(super) fn org_heading(&self) -> String {
        match &self.org_page {
            OrgPage::Home => "COLLECTIONS & VISIBILITY".into(),
            OrgPage::Collections => "COLLECTIONS".into(),
            OrgPage::Collection(id) => self.org_collection(id).map_or("COLLECTION".into(), |c| c.name.to_uppercase()),
            OrgPage::Wallpaper(_) => "COLLECTION WALLPAPER".into(),
            OrgPage::HiddenSystems => "HIDDEN SYSTEMS".into(),
            OrgPage::HiddenCollections => "HIDDEN COLLECTIONS".into(),
            OrgPage::Folder => "SLOT. FOLDER".into(),
            OrgPage::CollectionWallpapers => "COLLECTIONS".into(),
            OrgPage::System(key) => Platform::parse(key).map_or("SYSTEM".into(), |p| p.name().to_uppercase()),
            OrgPage::Ra => "RETROACHIEVEMENTS".into(),
            OrgPage::Confirm { title, .. } => title.clone(),
            OrgPage::ScopeChoice { name, .. } => name.to_uppercase(),
        }
    }

    /// The path over the heading.
    pub(super) fn org_path(&self) -> &'static str {
        if matches!(self.org_return, ShelfOverlay::WallpaperSettings { .. }) { return "Interface \u{203a} Wallpapers" }
        if self.org_page == OrgPage::Ra && self.org_stack.is_empty() { "Menu" } else { "Menu \u{203a} Library" }
    }

    /// Which lists the slot. folder keeps for every handheld (Shared) and
    /// which stay on this one; switching asks first.
    fn scope_rows(&self, out: &mut Vec<OrgRow>) {
        let Some(scopes) = &self.org_scopes else { return };
        for (category, name) in CATEGORIES {
            let shared = match category {
                "collections" => scopes.collections, "hidden_games" => scopes.hidden_games,
                "hidden_systems" => scopes.hidden_systems, _ => scopes.hidden_collections,
            };
            out.push(row(scope_label(name, out_w() < 600), if shared { "Shared" } else { "Local" },
                Act::Scope(category, name, shared)));
        }
    }

    /// Shared ⇄ Local: both lists are kept, so another press brings the
    /// other back (beta16.1). The list switched to, when empty, starts as
    /// a copy of the one left, so nothing disappears (beta21.5); when both
    /// have their own, a page asks which to keep. The value turns at once;
    /// the worker saves it and says so.
    fn switch_scope(&mut self, category: &'static str, name: &'static str, shared: bool) {
        let to_shared = !shared;
        let (to_empty, from_empty, differ) = Self::org_root()
            .map_or((true, true, false), |root| crate::organizer::scope_lists(&root, category, to_shared));
        if !to_empty && !from_empty && differ {
            self.org_go(OrgPage::ScopeChoice { category, name, to_shared });
            return;
        }
        self.apply_scope(category, name, to_shared, if to_empty && !from_empty { "copy" } else { "none" });
    }

    fn apply_scope(&mut self, category: &str, name: &str, to_shared: bool, carry: &str) {
        if let Some(scopes) = self.org_scopes.as_mut() {
            match category {
                "collections" => scopes.collections = to_shared, "hidden_games" => scopes.hidden_games = to_shared,
                "hidden_systems" => scopes.hidden_systems = to_shared, _ => scopes.hidden_collections = to_shared,
            }
        }
        self.open_organizer(json!({"page":"native_edit",
            "notice": format!("{name}: {}", if to_shared { "Shared" } else { "Local" }),
            "command": {"action":"scope","category":category,"enabled":to_shared,"carry":carry}}));
    }

    pub(super) fn org_rows(&self) -> Vec<OrgRow> {
        let o = &self.organization;
        let mut out = Vec::new();
        match &self.org_page {
            OrgPage::Home => {
                out.push(row("Collections", count(o.collections.len()), Act::Open(OrgPage::Collections)));
                out.push(row("Hide Games", "", Act::Android(json!({"page":"all_games"}))));
                out.push(row("Hidden Games", count(o.hidden_games.len()), Act::Android(json!({"page":"hidden_games"}))));
                out.push(row("Hidden Systems", count(o.hidden_systems.len()), Act::Open(OrgPage::HiddenSystems)));
                out.push(row("Hidden Collections", count(o.hidden_collections.len()), Act::Open(OrgPage::HiddenCollections)));
            }
            OrgPage::Collections => {
                if o.collections.len() < crate::organizer::MAX_COLLECTIONS {
                    out.push(row("New Collection", "+", Act::Name(None)));
                } else {
                    let mut full = row(super::collection_picker::limit_text(), "", Act::Nothing);
                    full.lit = false;
                    out.push(full);
                }
                for c in &o.collections {
                    let value = if o.hidden_collections.contains(&c.id) { "Hidden".into() } else { games(c.games.len()) };
                    out.push(row(c.name.clone(), value, Act::Open(OrgPage::Collection(c.id.clone()))));
                }
            }
            OrgPage::Collection(id) => if let Some(c) = self.org_collection(id) {
                // Shelves' X on a collection (beta17): what it holds and its
                // name, order, visibility; moving it is done on Shelves itself.
                let hidden = o.hidden_collections.contains(id);
                out.push(row("Games", count(c.games.len()), Act::Android(json!({"page":"add_games","id":id}))));
                out.push(row("Rename", "", Act::Name(Some((id.clone(), c.name.clone())))));
                out.push(row("Sort", if c.game_order.is_some() { "Custom Order" } else { "Alphabetical" },
                    if c.game_order.is_some() {
                        Act::Command(json!({"action":"alphabetical","id":id}), "Sorted alphabetically".into())
                    } else { Act::Nothing }));
                out.push(row(if hidden { "Show" } else { "Hide" }, "",
                    Act::Command(json!({"action":"hide_collection","id":id,"enabled":!hidden}),
                        if hidden { format!("{} shown", c.name) } else { format!("{} hidden", c.name) })));
                out.push(row("Delete", "", Act::Open(OrgPage::Confirm {
                    title: "DELETE COLLECTION".into(),
                    // No sentence under the title (Siham, beta18): Cancel or Delete.
                    text: String::new(),
                    button: "Delete",
                    command: json!({"action":"delete","id":id}),
                    notice: format!("{} deleted", c.name),
                })));
            },
            OrgPage::Wallpaper(id) => {
                let current = self.org_collection(id).and_then(|c| c.wallpaper.clone());
                use crate::settings::WallpaperPick as W;
                let mut pick = |label: String, mode: &str, file: Option<&str>, on: bool| {
                    let mut command = json!({"action":"wallpaper","id":id,"mode":mode});
                    if let Some(file) = file { command["file"] = json!(file); }
                    out.push(row(label, if on { "Selected" } else { "" }, Act::Command(command, "Wallpaper saved".into())));
                };
                pick("General".into(), "general", None, current.is_none());
                pick("None".into(), "none", None, current == Some(W::None));
                pick("slot.".into(), "slot", None, current == Some(W::Slot));
                for file in &self.org_wallpapers {
                    pick(file.clone(), "file", Some(file), current == Some(W::File(file.clone())));
                }
            }
            OrgPage::CollectionWallpapers => {
                if o.collections.is_empty() {
                    let mut none = row("No collections yet.", "", Act::Nothing);
                    none.lit = false;
                    out.push(none);
                }
                for c in &o.collections {
                    out.push(row(c.name.clone(), wallpaper_name(c.wallpaper.as_ref()),
                        Act::Open(OrgPage::Wallpaper(c.id.clone()))));
                }
            }
            OrgPage::HiddenSystems => for p in Platform::ALL {
                let key = p.dir_name().to_ascii_lowercase();
                let hidden = o.hidden_systems.contains(&key);
                out.push(row(p.name(), if hidden { "Hidden" } else { "Visible" },
                    Act::Command(json!({"action":"hide_system","key":key,"enabled":!hidden}),
                        if hidden { format!("{} shown", p.name()) } else { format!("{} hidden", p.name()) })));
            },
            OrgPage::HiddenCollections => for id in &o.hidden_collections {
                let name = self.org_collection(id).map_or("Unavailable collection".to_owned(), |c| c.name.clone());
                out.push(row(name.clone(), "Show",
                    Act::Command(json!({"action":"hide_collection","id":id,"enabled":false}), format!("{name} shown"))));
            },
            OrgPage::Folder => {
                // Its place, or its first copy as Library's row showed it.
                let value = match SLOT_FOLDER_COPY.load(Ordering::Acquire) {
                    101 => "Preparing".to_owned(),
                    100 => "Finalizing".to_owned(),
                    n if n >= 0 => format!("Copying {n}%"),
                    _ => place_name(SLOT_FOLDER.load(Ordering::Acquire), out_w() < 600).to_owned(),
                };
                out.push(row("Location", value, Act::FolderPlace));
                self.scope_rows(&mut out);
            }
            OrgPage::System(key) => {
                let hidden = o.hidden_systems.contains(key);
                let name = Platform::parse(key).map_or("System", |p| p.name());
                out.push(row(if hidden { "Show System" } else { "Hide System" }, if hidden { "Hidden" } else { "Visible" },
                    Act::Command(json!({"action":"hide_system","key":key,"enabled":!hidden}),
                        if hidden { format!("{name} shown") } else { format!("{name} hidden") })));
                out.push(row("Manage Library", "", Act::Open(OrgPage::Home)));
            }
            OrgPage::Ra => match RA_PAGE.lock().unwrap_or_else(|e| e.into_inner()).clone() {
                None => {
                    let mut wait = row("Loading…", "", Act::Nothing);
                    wait.lit = false;
                    out.push(wait);
                }
                Some(ra) if ra.user.is_empty() => {
                    out.push(row("Sign In", "", Act::RaWindow));
                    let mut note = row("Earn achievements in Casual mode.", "", Act::Nothing);
                    note.lit = false;
                    out.push(note);
                }
                Some(ra) => {
                    let mut player = row("Player", ra.user.clone(), Act::Nothing);
                    player.lit = false;
                    out.push(player);
                    let mut status = row("Status", ra.status.clone(), Act::Nothing);
                    status.lit = false;
                    out.push(status);
                    out.push(row("Game Start Notice", on_off(ra.launch), Act::RaToggle(93, "launch")));
                    out.push(row("Progress", on_off(ra.progress), Act::RaToggle(94, "progress")));
                    out.push(row("Challenges", on_off(ra.challenges), Act::RaToggle(95, "challenges")));
                    out.push(row("Achievements & Account", "", Act::RaWindow));
                }
            },
            OrgPage::ScopeChoice { category, name, to_shared } => {
                let lower = name.to_lowercase();
                let mut note = row(if *to_shared {
                    format!("The slot. folder has its own {lower} for every handheld.")
                } else {
                    format!("This handheld has its own {lower}.")
                }, "", Act::Nothing);
                note.lit = false;
                out.push(note);
                let (keep, copy) = if *to_shared {
                    ("Use the shared ones", "Share this handheld's")
                } else {
                    ("Use this handheld's", "Copy the shared ones")
                };
                out.push(row(keep, "", Act::ScopeTo(*category, *name, *to_shared, "none")));
                out.push(row(copy, "", Act::ScopeTo(*category, *name, *to_shared, "copy")));
                out.push(row("Combine both", "", Act::ScopeTo(*category, *name, *to_shared, "combine")));
            }
            OrgPage::Confirm { text, button, command, notice, .. } => {
                if !text.is_empty() {
                    let mut note = row(text.clone(), "", Act::Nothing);
                    note.lit = false;
                    out.push(note);
                }
                out.push(row("Cancel", "", Act::Back));
                out.push(row(*button, "", Act::Command(command.clone(), notice.clone())));
            }
        }
        if out.is_empty() {
            let mut empty = row("Nothing here", "", Act::Nothing);
            empty.lit = false;
            out.push(empty);
        }
        out
    }

    pub(super) fn organizer_lines(&self, row: usize) -> (String, Vec<(String, String, bool)>, usize, Vec<(&'static str, &'static str)>) {
        let rows = self.org_rows();
        let row = row.min(rows.len().saturating_sub(1));
        let actionable = rows.get(row).is_some_and(|r| !matches!(r.act, Act::Nothing));
        let mut hints = Vec::new();
        if actionable { hints.push(("A", "Select")); }
        hints.push(("B", "Back"));
        (self.org_heading(), rows.into_iter().map(|r| (r.label, r.value, r.lit)).collect(), row, hints)
    }

    pub(super) fn organizer_key(&mut self, code: i32) {
        let ShelfOverlay::Organizer { row } = self.overlay else { return };
        let rows = self.org_rows();
        match code {
            19 | 20 | 102 | 103 | 104 | 105 => {
                let code = match code { 104 => 102, 105 => 103, c => c };
                self.overlay = ShelfOverlay::Organizer { row: move_menu_row(row, code, rows.len(), self.menu_repeat_dispatch) };
            }
            96 => if let Some(r) = rows.into_iter().nth(row) {
                match r.act {
                    Act::Open(page) => self.org_go(page),
                    Act::Android(target) => self.open_organizer(target),
                    Act::Command(command, notice) => {
                        let confirming = matches!(self.org_page, OrgPage::Confirm { .. });
                        let deleted = command.get("action").and_then(Value::as_str) == Some("delete");
                        self.open_organizer(json!({"page":"native_edit","command":command,"notice":notice}));
                        // A confirmed change returns to its page; a deleted
                        // collection's page is gone too.
                        if confirming { self.org_back(); }
                        if deleted { self.org_back(); }
                    }
                    Act::Name(None) => self.open_organizer(json!({"page":"native_new","keys":[]})),
                    Act::Name(Some((id, name))) => self.open_organizer(json!({"page":"native_rename","id":id,"name":name})),
                    Act::Scope(category, name, shared) => self.switch_scope(category, name, shared),
                    Act::ScopeTo(category, name, to_shared, carry) => {
                        // Back on slot. Folder first: its value then turns.
                        self.org_back();
                        self.apply_scope(category, name, to_shared, carry);
                    }
                    Act::FolderPlace => if !self.external_pending {
                        // The same Android choice as before (beta16): its
                        // picker and copy are unchanged; the page updates
                        // from what Android reports.
                        UI_ACTION.lock().unwrap_or_else(|e| e.into_inner()).push_back(70);
                        self.external_pending = true;
                    },
                    Act::RaWindow => if !self.external_pending {
                        // Kept behind Android's window until it shows, as before.
                        UI_ACTION.lock().unwrap_or_else(|e| e.into_inner()).push_back(3);
                        self.external_pending = true;
                    },
                    Act::RaToggle(action, key) => {
                        // Shown at once; Android keeps it and says so again.
                        if let Some(ra) = RA_PAGE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                            match key { "launch" => ra.launch = !ra.launch,
                                "progress" => ra.progress = !ra.progress, _ => ra.challenges = !ra.challenges }
                        }
                        UI_ACTION.lock().unwrap_or_else(|e| e.into_inner()).push_back(action);
                    }
                    Act::Back => self.org_back(),
                    Act::Nothing => {}
                }
            },
            21 | 22 => match rows.into_iter().nth(row).map(|r| r.act) {
                Some(Act::RaToggle(action, key)) => {
                    if let Some(ra) = RA_PAGE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                        match key { "launch" => ra.launch = !ra.launch,
                            "progress" => ra.progress = !ra.progress, _ => ra.challenges = !ra.challenges }
                    }
                    UI_ACTION.lock().unwrap_or_else(|e| e.into_inner()).push_back(action);
                }
                Some(Act::Scope(category, name, shared)) => self.switch_scope(category, name, shared),
                _ => {}
            },
            97 => self.org_back(),
            108 => self.overlay = ShelfOverlay::None,
            _ => {}
        }
    }
}

fn wallpaper_name(pick: Option<&crate::settings::WallpaperPick>) -> String {
    use crate::settings::WallpaperPick as W;
    match pick {
        None => "General".into(),
        Some(W::None) => "None".into(),
        Some(W::Slot) => "slot.".into(),
        Some(W::File(file)) => file.trim_end_matches(".png").trim_end_matches(".PNG").to_owned(),
        Some(_) => "General".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slot_folder_rows_fit_the_rg_rotate() {
        // draw_controls' arithmetic on the Rotate's 480 canvas pixels: the
        // value's window beside its label, the value up to 10 % smaller.
        let width = 480.0;
        let pad = slot_ui::MENU_PAD as f32 * 0.79;
        let w = |text: &str| slot_ui::quick_face_width(text) as f32 * 0.79;
        let mut rows = vec![("Location", place_name(1, true)), ("Location", place_name(2, true)),
            ("Location", "Copying 100%"), ("Location", "Finalizing"), ("Location", "Preparing")];
        for (_, name) in CATEGORIES {
            rows.push((scope_label(name, true), "Shared"));
            rows.push((scope_label(name, true), "Local"));
        }
        for (label, value) in rows {
            let window = (width - 34.0 - (37.0 + w(label) - pad + 18.0)).max(60.0);
            assert!(w(value) * 0.9 <= window, "{label} / {value}: {} > {window}", w(value) * 0.9);
        }
    }

    #[test]
    fn wallpaper_names_read_as_in_the_menu() {
        use crate::settings::WallpaperPick as W;
        assert_eq!(wallpaper_name(None), "General");
        assert_eq!(wallpaper_name(Some(&W::None)), "None");
        assert_eq!(wallpaper_name(Some(&W::File("Pokemon.png".into()))), "Pokemon");
        assert_eq!(games(1), "1 game");
        assert_eq!(games(3), "3 games");
    }
}
